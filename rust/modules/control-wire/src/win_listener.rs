// SPDX-License-Identifier: GPL-3.0-or-later
//! Logon-scoped Windows message-pipe listener. The daemon owns dispatch.
use crate::win_client::{last_error, perform, session, Handle, Scope};
use crate::win_listener_policy::{self, Incoming, Queue, READ_TIMEOUT_MS, REPLY_TIMEOUT_MS};
use crate::win_policy::{Direction, Error, ERROR_IO_PENDING};
use crate::{encode_error, frame_serialized_reply, MAX_PACKET};
use serde_json::Value;
use std::cell::UnsafeCell;
use std::mem::size_of;
use std::os::windows::io::{AsHandle, BorrowedHandle};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{
        GetLastError, LocalFree, ERROR_ALREADY_EXISTS, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
        WAIT_TIMEOUT,
    },
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
    },
    System::{
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientSessionId, PIPE_READMODE_MESSAGE,
            PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
        },
        Threading::{
            CreateEventW, CreateMutexW, ResetEvent, SetEvent, WaitForMultipleObjects,
            WaitForSingleObject, INFINITE,
        },
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
    },
};

fn event() -> Result<Handle, Error> {
    let h = unsafe { CreateEventW(null(), 1, 0, null()) };
    if h.is_null() {
        Err(last_error("Create IPC event"))
    } else {
        Ok(Handle(h))
    }
}

fn create_pipe(scope: &Scope, first: bool) -> Result<Handle, Error> {
    struct Descriptor(PSECURITY_DESCRIPTOR);
    impl Drop for Descriptor {
        fn drop(&mut self) {
            unsafe { LocalFree(self.0.cast()) };
        }
    }
    // Protected DACL grants access to this logon SID only, including UAC-linked tokens.
    let dacl: Vec<u16> = "D:P(A;;GA;;;"
        .encode_utf16()
        .chain(scope.sid.iter().copied())
        .chain(")".encode_utf16())
        .chain([0])
        .collect();
    let mut raw = null_mut();
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            dacl.as_ptr(),
            SDDL_REVISION_1,
            &mut raw,
            null_mut(),
        )
    } == 0
    {
        return Err(last_error("Restrict local control access"));
    }
    let desc = Descriptor(raw);
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: desc.0,
        bInheritHandle: 0,
    };
    let name = scope.pipe_name();
    let flags = PIPE_ACCESS_DUPLEX
        | FILE_FLAG_OVERLAPPED
        | if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
    let h = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            flags,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            MAX_PACKET as u32,
            MAX_PACKET as u32,
            200,
            &security,
        )
    };
    if h == INVALID_HANDLE_VALUE {
        Err(last_error("Create Glyphfall pipe"))
    } else {
        Ok(Handle(h))
    }
}

struct WaitForClient<'a> {
    pipe: &'a Handle,
    stop: &'a Handle,
    ready: Handle,
    op: Box<UnsafeCell<OVERLAPPED>>,
    pending: bool,
}
impl Incoming for WaitForClient<'_> {
    fn start(&mut self) -> Result<(), u32> {
        if unsafe { ConnectNamedPipe(self.pipe.0, self.op.get()) } != 0 {
            return Ok(());
        }
        let code = unsafe { GetLastError() };
        self.pending = code == ERROR_IO_PENDING;
        Err(code)
    }
    fn wait_for_connect(&mut self) -> bool {
        let handles = [self.stop.0, self.ready.0];
        unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) == WAIT_OBJECT_0 + 1 }
    }
    fn cancel(&mut self) {
        unsafe { CancelIoEx(self.pipe.0, self.op.get()) };
    }
    fn finish(&mut self, blocking: bool) -> bool {
        const ERROR_IO_INCOMPLETE: u32 = 996;
        let mut n = 0;
        let good =
            unsafe { GetOverlappedResult(self.pipe.0, self.op.get(), &mut n, i32::from(blocking)) }
                != 0;
        self.pending = !good && unsafe { GetLastError() } == ERROR_IO_INCOMPLETE;
        good
    }
}
impl Drop for WaitForClient<'_> {
    fn drop(&mut self) {
        if self.pending {
            self.cancel();
            self.finish(true);
        }
    }
}

fn connect(pipe: &Handle, stop: &Handle) -> Result<bool, Error> {
    let ready = event()?;
    let op = OVERLAPPED {
        hEvent: ready.0,
        ..Default::default()
    };
    let mut io = WaitForClient {
        pipe,
        stop,
        ready,
        op: Box::new(UnsafeCell::new(op)),
        pending: false,
    };
    Ok(win_listener_policy::connect(&mut io))
}

pub struct Peer(Handle);
impl Peer {
    fn send(self, mut packet: Vec<u8>) {
        // A dropped or hung client cannot abort dispatch or stall it indefinitely.
        let deadline = Instant::now() + Duration::from_millis(REPLY_TIMEOUT_MS);
        let _ = perform(&self.0, &mut packet, Direction::Write, deadline);
    }
    pub fn reply_json(self, value: &Value) {
        match serde_json::to_vec(value) {
            Ok(bytes) => self.reply_serialized(bytes),
            Err(e) => self.send(encode_error(&e.to_string())),
        }
    }
    /// Accepts one already-serialized JSON response, framed like the C++ peer.
    pub fn reply_serialized(self, body: Vec<u8>) {
        self.send(frame_serialized_reply(body));
    }
    pub fn reply_error(self, error: &str) {
        self.send(encode_error(error));
    }
}

pub struct Pending<T> {
    pub options: T,
    pub peer: Peer,
}

struct Requests<T> {
    queue: Queue<Pending<T>>,
    failure: Option<Error>,
}
struct Shared<T> {
    requests: Mutex<Requests<T>>,
    ready: Handle,
    stop: Handle,
}

pub struct PipeListener<T> {
    state: Arc<Shared<T>>,
    thread: Option<JoinHandle<()>>,
    _lock: Handle,
}

fn run<T>(
    scope: &Scope,
    state: &Shared<T>,
    mut pipe: Handle,
    validator: impl Fn(Vec<String>) -> Result<(String, T), String>,
) -> Result<(), Error> {
    while unsafe { WaitForSingleObject(state.stop.0, 0) } == WAIT_TIMEOUT {
        if !connect(&pipe, &state.stop)? {
            let replacement = create_pipe(scope, false)?;
            pipe = replacement;
            continue;
        }
        let peer = Peer(pipe);
        // Keep an instance available while processing the connected peer.
        pipe = create_pipe(scope, false)?;
        let request = (|| -> Result<T, String> {
            let mut id = 0u32;
            let sender =
                (unsafe { GetNamedPipeClientSessionId(peer.0 .0, &mut id) } != 0).then_some(id);
            if sender.is_none() {
                return Err("Wrong interactive session".into());
            }
            win_listener_policy::check_session(sender, session().map_err(|e| e.to_string())?)?;
            let mut bytes = vec![0u8; MAX_PACKET];
            let deadline = Instant::now() + Duration::from_millis(READ_TIMEOUT_MS);
            let n = perform(&peer.0, &mut bytes, Direction::Read, deadline)
                .map_err(|e| e.to_string())?;
            win_listener_policy::validate(&bytes[..n], &validator)
        })();
        match request {
            Ok(options) => {
                let mut state_guard = state.requests.lock().unwrap_or_else(|e| e.into_inner());
                match state_guard.queue.push(Pending { options, peer }) {
                    Ok(()) => {
                        unsafe { SetEvent(state.ready.0) };
                    }
                    Err(unaccepted) => {
                        drop(state_guard);
                        unaccepted.peer.reply_error("Too many pending requests");
                    }
                }
            }
            Err(e) => peer.reply_error(&e),
        }
    }
    Ok(())
}

impl<T: Send + 'static> PipeListener<T> {
    /// The validator calls the ordinary CLI options parser and returns its
    /// parsed command name plus daemon-dispatch state. It must not do desktop work.
    pub fn bind(
        validator: impl Fn(Vec<String>) -> Result<(String, T), String> + Send + 'static,
    ) -> Result<Self, Error> {
        let scope = Scope::current()?;
        let name = scope.daemon_key();
        let raw = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        let error = unsafe { GetLastError() };
        if raw.is_null() {
            return Err(Error::protocol("Another Glyphfall daemon is running"));
        }
        let lock = Handle(raw);
        if error == ERROR_ALREADY_EXISTS {
            return Err(Error::protocol("Another Glyphfall daemon is running"));
        }
        let state = Arc::new(Shared {
            requests: Mutex::new(Requests {
                queue: Queue::default(),
                failure: None,
            }),
            ready: event()?,
            stop: event()?,
        });
        let first = create_pipe(&scope, true)?;
        let shared = Arc::clone(&state);
        let thread = thread::Builder::new()
            .name("glyphfall-ipc".into())
            .spawn(move || {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(&scope, &shared, first, validator)
                }))
                .unwrap_or(Err(Error::protocol("Glyphfall listener panicked")));
                if let Err(error) = outcome {
                    shared
                        .requests
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .failure = Some(error);
                    unsafe { SetEvent(shared.ready.0) };
                }
            })
            .map_err(|e| {
                Error::system(
                    "Create Glyphfall listener thread",
                    e.raw_os_error().unwrap_or(0) as u32,
                )
            })?;
        Ok(Self {
            state,
            thread: Some(thread),
            _lock: lock,
        })
    }

    /// Manual-reset signal: wait for a queued request or listener failure.
    pub fn ready_event(&self) -> BorrowedHandle<'_> {
        self.as_handle()
    }

    /// Drain one request without blocking. Leave dispatch/reply on the caller's
    /// thread and hold no queue lock while it runs.
    pub fn accept_one(&self) -> Result<Option<Pending<T>>, Error> {
        let mut guard = self
            .state
            .requests
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(e) = &guard.failure {
            return Err(e.clone());
        }
        let request = guard.queue.pop();
        if request.is_some() && guard.queue.is_empty() {
            unsafe { ResetEvent(self.state.ready.0) };
        }
        Ok(request)
    }
}

impl<T> AsHandle for PipeListener<T> {
    fn as_handle(&self) -> BorrowedHandle<'_> {
        // The state owns this event and cannot be dropped during the borrow.
        unsafe { BorrowedHandle::borrow_raw(self.state.ready.0) }
    }
}

impl<T> Drop for PipeListener<T> {
    fn drop(&mut self) {
        unsafe { SetEvent(self.state.stop.0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
