// SPDX-License-Identifier: GPL-3.0-or-later
//! Native, blocking Rust wrapper around one overlapped Windows pipe transaction.
use crate::win_policy::{self, Connect, Direction, Error, Transfer, ERROR_IO_PENDING};
use crate::{decode_packet, encode_request, Transport, MAX_PACKET};
use serde_json::Value;
use std::cell::UnsafeCell;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GetLastError, LocalFree, GENERIC_READ, GENERIC_WRITE, HANDLE,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    },
    Security::{
        Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenLogonSid, TOKEN_GROUPS,
        TOKEN_QUERY,
    },
    Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
        SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    },
    System::{
        Pipes::{
            GetNamedPipeServerProcessId, GetNamedPipeServerSessionId, SetNamedPipeHandleState,
            WaitNamedPipeW, PIPE_READMODE_MESSAGE,
        },
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            CreateEventW, GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
            WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
    },
};

#[derive(Debug)]
pub enum RequestError {
    Transport(Error),
    Wire(String),
}
impl std::fmt::Display for RequestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(e) => write!(f, "{e}"),
            Self::Wire(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for RequestError {}
impl From<Error> for RequestError {
    fn from(error: Error) -> Self {
        Self::Transport(error)
    }
}

pub(crate) struct Handle(pub(crate) HANDLE);
// Win32 handles are owned by the wrapper and work across threads. This wrapper
// only closes on last owner drop; synchronization of I/O and signals is external.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // Instances are built only from successful APIs returning owned handles.
        unsafe { CloseHandle(self.0) };
    }
}

pub(crate) fn last_error(action: &'static str) -> Error {
    Error::system(action, unsafe { GetLastError() })
}

pub(crate) fn session() -> Result<u32, Error> {
    let mut id = 0;
    if unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut id) } == 0 {
        return Err(last_error("Read interactive session"));
    }
    Ok(id)
}

pub(crate) fn logon_sid(process: HANDLE) -> Result<Vec<u16>, Error> {
    let mut raw = null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw) } == 0 {
        return Err(last_error("Open logon token"));
    }
    let token = Handle(raw);
    let mut bytes = 0;
    unsafe { GetTokenInformation(token.0, TokenLogonSid, null_mut(), 0, &mut bytes) };
    if bytes < size_of::<TOKEN_GROUPS>() as u32 {
        return Err(last_error("Read logon SID"));
    }
    // Ensure TOKEN_GROUPS alignment and keep the object owning its SID storage live.
    let mut buffer = vec![0usize; (bytes as usize).div_ceil(size_of::<usize>())];
    if unsafe {
        GetTokenInformation(
            token.0,
            TokenLogonSid,
            buffer.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        )
    } == 0
    {
        return Err(last_error("Read logon SID"));
    }
    let groups = unsafe { &*buffer.as_ptr().cast::<TOKEN_GROUPS>() };
    if groups.GroupCount == 0 {
        return Err(Error::protocol("Convert logon SID"));
    }
    let mut raw_string = null_mut();
    if unsafe { ConvertSidToStringSidW(groups.Groups[0].Sid, &mut raw_string) } == 0 {
        return Err(last_error("Convert logon SID"));
    }
    struct Local(*mut u16);
    impl Drop for Local {
        fn drop(&mut self) {
            unsafe { LocalFree(self.0.cast()) };
        }
    }
    let local = Local(raw_string);
    let mut len = 0;
    // ConvertSidToStringSidW hands us a system-owned, NUL-terminated string.
    unsafe {
        while *local.0.add(len) != 0 {
            len += 1;
        }
        Ok(std::slice::from_raw_parts(local.0, len).to_vec())
    }
}

fn remaining_ms(deadline: Instant) -> u32 {
    let nanos = deadline
        .saturating_duration_since(Instant::now())
        .as_nanos();
    nanos.div_ceil(1_000_000).min((u32::MAX - 1) as u128) as u32
}

struct Connector<'a> {
    name: &'a [u16],
    current_sid: &'a [u16],
    deadline: Instant,
}
impl Connect for Connector<'_> {
    type Pipe = Handle;
    fn create_file(&mut self) -> Result<Handle, u32> {
        let raw = unsafe {
            CreateFileW(
                self.name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                null_mut(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            Err(unsafe { GetLastError() })
        } else {
            Ok(Handle(raw))
        }
    }
    fn remaining_ms(&mut self) -> u32 {
        remaining_ms(self.deadline)
    }
    fn wait_named_pipe(&mut self, ms: u32) -> bool {
        unsafe { WaitNamedPipeW(self.name.as_ptr(), ms) != 0 }
    }
    fn server_session(&mut self, pipe: &Handle) -> Option<u32> {
        let mut id = 0;
        (unsafe { GetNamedPipeServerSessionId(pipe.0, &mut id) } != 0).then_some(id)
    }
    fn client_session(&mut self) -> Result<u32, Error> {
        session()
    }
    fn server_pid(&mut self, pipe: &Handle) -> Option<u32> {
        let mut pid = 0;
        (unsafe { GetNamedPipeServerProcessId(pipe.0, &mut pid) } != 0).then_some(pid)
    }
    fn set_message_mode(&mut self, pipe: &Handle) -> bool {
        unsafe { SetNamedPipeHandleState(pipe.0, &PIPE_READMODE_MESSAGE, null(), null()) != 0 }
    }
    fn same_logon(&mut self, pid: u32) -> Result<bool, Error> {
        let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if raw.is_null() {
            return Ok(false);
        }
        let process = Handle(raw);
        Ok(logon_sid(process.0)? == self.current_sid)
    }
}

struct Operation<'a> {
    pipe: &'a Handle,
    event: Handle,
    op: Box<UnsafeCell<OVERLAPPED>>,
    data: &'a mut [u8],
    direction: Direction,
    deadline: Instant,
    pending: bool,
}
impl Transfer for Operation<'_> {
    fn begin(&mut self) -> Result<u32, u32> {
        let mut n = 0;
        let len = self.data.len() as u32;
        let success = unsafe {
            match self.direction {
                Direction::Read => ReadFile(
                    self.pipe.0,
                    self.data.as_mut_ptr(),
                    len,
                    &mut n,
                    self.op.get(),
                ),
                Direction::Write => {
                    WriteFile(self.pipe.0, self.data.as_ptr(), len, &mut n, self.op.get())
                }
            }
        };
        if success != 0 {
            return Ok(n);
        }
        let code = unsafe { GetLastError() };
        self.pending = code == ERROR_IO_PENDING;
        Err(code)
    }
    fn wait(&mut self) -> bool {
        unsafe { WaitForSingleObject(self.event.0, remaining_ms(self.deadline)) == WAIT_OBJECT_0 }
    }
    fn cancel(&mut self) {
        unsafe { CancelIoEx(self.pipe.0, self.op.get()) };
    }
    fn complete(&mut self, blocking: bool) -> Result<u32, u32> {
        const ERROR_IO_INCOMPLETE: u32 = 996;
        let mut n = 0;
        let good =
            unsafe { GetOverlappedResult(self.pipe.0, self.op.get(), &mut n, i32::from(blocking)) };
        if good != 0 {
            self.pending = false;
            return Ok(n);
        }
        let code = unsafe { GetLastError() };
        self.pending = code == ERROR_IO_INCOMPLETE;
        Err(code)
    }
}
impl Drop for Operation<'_> {
    fn drop(&mut self) {
        // Defensive cleanup also covers unwinding or a failed nonblocking reap.
        if self.pending {
            self.cancel();
            let _ = self.complete(true);
        }
    }
}

pub(crate) fn perform(
    pipe: &Handle,
    data: &mut [u8],
    direction: Direction,
    deadline: Instant,
) -> Result<usize, Error> {
    let event = unsafe { CreateEventW(null(), 1, 0, null()) };
    if event.is_null() {
        return Err(last_error("Create IPC event"));
    }
    let op = OVERLAPPED {
        hEvent: event,
        ..Default::default()
    };
    let len = data.len() as u32;
    let mut io = Operation {
        pipe,
        event: Handle(event),
        op: Box::new(UnsafeCell::new(op)),
        data,
        direction,
        deadline,
        pending: false,
    };
    win_policy::transfer(&mut io, direction, len).map(|n| n as usize)
}

/// Return the root used by the isolated control namespace, if selected.
pub fn test_home_dir() -> Result<Option<&'static std::path::Path>, Error> {
    Ok(crate::win_scope::current()?.map(|home| home.root.as_path()))
}

/// Derive both the pipe name and the singleton mutex from the same scope.
pub(crate) struct Scope {
    pub(crate) name: Vec<u16>,
    pub(crate) sid: Vec<u16>,
}
impl Scope {
    pub(crate) fn current() -> Result<Self, Error> {
        let home = crate::win_scope::current()?;
        let sid = logon_sid(unsafe { GetCurrentProcess() })?;
        let name = crate::win_scope::session_name(&sid, session()?, home);
        Ok(Self { name, sid })
    }
    pub(crate) fn pipe_name(&self) -> Vec<u16> {
        r"\\.\pipe\"
            .encode_utf16()
            .chain(self.name.iter().copied())
            .chain([0])
            .collect()
    }
    pub(crate) fn daemon_key(&self) -> Vec<u16> {
        r"Local\"
            .encode_utf16()
            .chain(self.name.iter().copied())
            .chain("-daemon".encode_utf16())
            .chain([0])
            .collect()
    }
}

/// Connect to the verified current-logon endpoint and exchange one JSON packet.
/// Retail rejects a requested test namespace; the QA feature uses its own
/// C++-compatible identifier and keeps all ordinary peer identity checks.
pub fn request(args: &[String], timeout_ms: u32) -> Result<Value, RequestError> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.into());
    let scope = Scope::current()?;
    let name = scope.pipe_name();
    let (pipe, _) = win_policy::open_pipe(&mut Connector {
        name: &name,
        current_sid: &scope.sid,
        deadline,
    })?;
    let mut body =
        encode_request(Transport::WindowsMessagePipe, args).map_err(RequestError::Wire)?;
    perform(&pipe, &mut body, Direction::Write, deadline)?;
    let mut response = vec![0u8; MAX_PACKET];
    let len = perform(&pipe, &mut response, Direction::Read, deadline)?;
    decode_packet(Transport::WindowsMessagePipe, &response[..len]).map_err(RequestError::Wire)
}
