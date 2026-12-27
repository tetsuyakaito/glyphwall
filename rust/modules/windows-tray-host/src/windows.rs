// SPDX-License-Identifier: GPL-3.0-or-later
//! Native x64 tray host, intentionally not yet wired into daemon or picker.

use super::{route, IconHost, IconState, Mode, Notice, RouteHost, Status};
use glyphfall_windows_tray_policy::{ItemKind, Route, Tray, DEFAULT_MENU_ITEM};
use std::{
    cell::Cell,
    env, fs, io,
    mem::size_of,
    os::windows::{ffi::OsStringExt, io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    process::{Command, Stdio},
    sync::{mpsc::sync_channel, Arc, Mutex, MutexGuard},
    thread::{self, JoinHandle},
};
use windows_sys::{core::w, Win32::{
    Foundation::{CloseHandle, GetLastError, LocalFree, SetLastError, ERROR_ALREADY_EXISTS,
        ERROR_CLASS_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, POINT, WAIT_OBJECT_0, WPARAM},
    Globalization::{MultiByteToWideChar, CP_UTF8},
    Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenLogonSid,
        TOKEN_GROUPS, TOKEN_QUERY},
    Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, SYNCHRONIZE},
    System::{
        LibraryLoader::GetModuleHandleW, RemoteDesktop::ProcessIdToSessionId,
        Threading::{CreateMutexW, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
            OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, WaitForSingleObject,
            CREATE_NO_WINDOW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::{
        Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NOTIFYICONDATAW},
        WindowsAndMessaging::*,
    },
}};

const CALLBACK: u32 = WM_APP + 1;
const REFRESH: u32 = WM_APP + 2;
const SHOW_PICKER: u32 = WM_APP + 421;
const EXIT_PICKER: u32 = WM_APP + 422;
const PICKER: &str = "glyphfall-gui.exe";
const ICON_TIMER: usize = 1;

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|e| e.into_inner())
}

fn units(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn convert(bytes: &[u8]) -> Vec<u16> {
    let mut output = [0u16; 128];
    let n = unsafe {
        MultiByteToWideChar(CP_UTF8, 0, bytes.as_ptr(), bytes.len() as i32,
            output.as_mut_ptr(), output.len() as i32)
    };
    output[..n.clamp(0, output.len() as i32) as usize].to_vec()
}

struct OwnedHandle(HANDLE);
impl OwnedHandle {
    fn new(raw: HANDLE) -> io::Result<Self> {
        if raw.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for OwnedHandle {
    fn drop(&mut self) { unsafe { CloseHandle(self.0); } }
}

fn logon_sid(process: HANDLE) -> io::Result<Vec<u16>> {
    let mut raw = null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = OwnedHandle::new(raw)?;
    let mut needed = 0;
    unsafe { GetTokenInformation(token.0, TokenLogonSid, null_mut(), 0, &mut needed); }
    if (needed as usize) < size_of::<TOKEN_GROUPS>() {
        return Err(io::Error::last_os_error());
    }
    // The Win32 data includes native pointers and requires pointer alignment.
    let mut buffer = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
    if unsafe { GetTokenInformation(token.0, TokenLogonSid, buffer.as_mut_ptr().cast(), needed, &mut needed) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let groups = unsafe { &*buffer.as_ptr().cast::<TOKEN_GROUPS>() };
    let mut sid = null_mut();
    if groups.GroupCount == 0 || unsafe { ConvertSidToStringSidW(groups.Groups[0].Sid, &mut sid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut size = 0;
    while unsafe { *sid.add(size) } != 0 { size += 1; }
    let result = unsafe { std::slice::from_raw_parts(sid, size) }.to_vec();
    unsafe { LocalFree(sid.cast()); }
    Ok(result)
}

fn pid_session(pid: u32) -> io::Result<u32> {
    let mut id = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut id) } != 0 { Ok(id) } else { Err(io::Error::last_os_error()) }
}

fn file_id(path: &Path) -> Option<(u32,u32,u32)> {
    let file = fs::File::open(path).ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return None;
    }
    (info.nFileIndexHigh != 0 || info.nFileIndexLow != 0)
        .then_some((info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow))
}

fn image(process: HANDLE) -> Option<PathBuf> {
    let mut path = vec![0u16; 32768];
    let mut n = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut n) } == 0 {
        return None;
    }
    path.truncate(n as usize);
    Some(std::ffi::OsString::from_wide(&path).into())
}

struct Identity {
    session: u32,
    sid: Vec<u16>,
    picker: Vec<u16>,
    owner: Vec<u16>,
    path: PathBuf,
}

impl Identity {
    fn load() -> io::Result<Self> {
        let sid = logon_sid(unsafe { GetCurrentProcess() })?;
        let session = pid_session(unsafe { GetCurrentProcessId() })?;
        let name = format!("Glyphfall-{}-{session}", String::from_utf16_lossy(&sid));
        let directory = env::current_exe()?.parent()
            .ok_or_else(|| io::Error::other("Missing executable directory"))?.to_path_buf();
        Ok(Self {
            session, sid, picker: units(&format!("{name}-picker")),
            owner: units(&format!("Local\\{name}-tray")),
            path: directory.join(PICKER),
        })
    }

    fn matches(&self, process: HANDLE, pid: u32) -> bool {
        if pid_session(pid).ok() != Some(self.session) || logon_sid(process).ok().as_ref() != Some(&self.sid) {
            return false;
        }
        let given = image(process).as_deref().and_then(file_id);
        match given.zip(file_id(&self.path)) {
            Some((a, b)) => a == b,
            None => false,
        }
    }

    fn notify(&self, notice: Notice) -> bool {
        let (message, wait) = match notice {
            Notice::Show => (SHOW_PICKER, false),
            Notice::Exit { wait } => (EXIT_PICKER, wait),
        };
        let hwnd = unsafe { FindWindowExW(HWND_MESSAGE, null_mut(), self.picker.as_ptr(), null()) };
        let mut pid = 0;
        if hwnd.is_null() || unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0 {
            return wait;
        }
        let Ok(process) = OwnedHandle::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }) else {
            return wait;
        };
        if !self.matches(process.0, pid) { return wait; }
        let waiting = if wait {
            // Keep the identity handle open and open only synchronize rights,
            // as the pinned code does. Check the resulting handle's identity
            // again to fail closed if the original process exited or raced.
            let Ok(handle) = OwnedHandle::new(unsafe { OpenProcess(
                SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }) else { return false; };
            if !self.matches(handle.0, pid) { return false; }
            Some(handle)
        } else { None };
        let mut current = 0;
        if unsafe { GetWindowThreadProcessId(hwnd, &mut current) } == 0 || current != pid {
            return false;
        }
        if message == SHOW_PICKER { unsafe { AllowSetForegroundWindow(pid); } }
        if unsafe { PostMessageW(hwnd, message, 0, 0) } == 0 { return false; }
        waiting.map_or(true, |process| unsafe { WaitForSingleObject(process.0, 10000) == WAIT_OBJECT_0 })
    }

    fn launch(&self) {
        if let Some(directory) = self.path.parent() {
            let _ = Command::new(&self.path)
                .current_dir(directory)
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }
}

/// Optional same-installation activation (not IPC), Window and target process
/// identity are checked before any message is posted.
pub fn notify_picker(notice: Notice) -> io::Result<bool> {
    if env::var_os("GF_TEST_HOME").is_some() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Tray disabled by GF_TEST_HOME"));
    }
    Ok(Identity::load()?.notify(notice))
}

struct Shared {
    tray: Mutex<Tray>,
    // Opaque HWND value only; post while held so teardown cannot invalidate
    // the handle between reading and posting. No blocking SendMessage.
    hwnd: Mutex<isize>,
}

pub struct WindowsTray {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl WindowsTray {
    /// Start a dedicated Shell-message thread. The caller is the future
    /// command consumer. A GF_TEST_HOME run never creates any tray UI.
    pub fn start(mode: Mode) -> io::Result<Option<Self>> {
        if env::var_os("GF_TEST_HOME").is_some() { return Ok(None); }
        let identity = Identity::load()?;
        let owner = unsafe { GetCurrentThreadId() };
        let shared = Arc::new(Shared { tray: Mutex::new(Tray::new(mode)), hwnd: Mutex::new(0) });
        let side = Arc::clone(&shared);
        let (ready, started) = sync_channel(1);
        let thread = thread::Builder::new().name("glyphfall-tray".into()).spawn(move || {
            let worker = Worker::new(side, identity, owner);
            let hwnd = worker.create();
            match hwnd {
                Ok(hwnd) => {
                    *lock(&worker.shared.hwnd) = hwnd as isize;
                    if ready.send(Ok(())).is_ok() {
                        worker.publish(hwnd, false);
                        let mut message = MSG::default();
                        while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
                            unsafe { DispatchMessageW(&message); }
                        }
                    }
                    *lock(&worker.shared.hwnd) = 0;
                    let mut icon = worker.icon_state.get();
                    icon.finish(&mut ShellIcon { worker: &worker, hwnd });
                    unsafe { DestroyWindow(hwnd); }
                }
                Err(error) => { let _ = ready.send(Err(error)); }
            }
        })?;
        match started.recv() {
            Ok(Ok(())) => Ok(Some(Self { shared, thread: Some(thread) })),
            res => {
                let _ = thread.join();
                match res {
                    Ok(Err(err)) => Err(err),
                    _ => Err(io::Error::other("Tray worker did not start")),
                }
            }
        }
    }

    pub fn update(&self, status: Status<'_>) {
        let changed = lock(&self.shared.tray).update(status, convert);
        if changed {
            let value = lock(&self.shared.hwnd);
            if *value != 0 { unsafe { PostMessageW(*value as HWND, REFRESH, 0, 0); } }
        }
    }

    pub fn take_command(&self) -> Option<&'static str> {
        lock(&self.shared.tray).take_command()
    }
}

impl Drop for WindowsTray {
    fn drop(&mut self) {
        {
            let hwnd = lock(&self.shared.hwnd);
            if *hwnd != 0 {
                unsafe {
                    PostMessageW(*hwnd as HWND, WM_CANCELMODE, 0, 0);
                    PostMessageW(*hwnd as HWND, WM_CLOSE, 0, 0);
                }
            }
        }
        if let Some(thread) = self.thread.take() { let _ = thread.join(); }
    }
}

struct Worker {
    shared: Arc<Shared>,
    identity: Identity,
    owner: u32,
    restart: u32,
    ownership: Cell<Option<OwnedHandle>>,
    icon_state: Cell<IconState>,
    publishing: Cell<bool>,
    refresh_pending: Cell<bool>,
    restart_pending: Cell<bool>,
}

impl Worker {
    fn new(shared: Arc<Shared>, identity: Identity, owner: u32) -> Box<Self> {
        Box::new(Self { shared, identity, owner,
            restart: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            ownership: Cell::new(None), icon_state: Cell::new(IconState::default()),
            publishing: Cell::new(false), refresh_pending: Cell::new(false), restart_pending: Cell::new(false),
        })
    }

    fn create(&self) -> io::Result<HWND> {
        let instance = unsafe { GetModuleHandleW(null()) };
        let class = WNDCLASSW { hInstance: instance, lpszClassName: w!("Glyphfall.Tray"),
            lpfnWndProc: Some(procedure), ..WNDCLASSW::default() };
        if unsafe { RegisterClassW(&class) } == 0 && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS {
            return Err(io::Error::last_os_error());
        }
        // Self is a worker-local Box and remains allocated until after DestroyWindow.
        let hwnd = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, class.lpszClassName, w!("Glyphfall"),
            WS_POPUP, 0,0,0,0, null_mut(), null_mut(), instance, std::ptr::from_ref(self).cast()) };
        if hwnd.is_null() { Err(io::Error::last_os_error()) } else { Ok(hwnd) }
    }

    fn publish(&self, hwnd: HWND, restarted: bool) {
        // A synchronous Shell operation can reenter the window procedure.
        // Defer nested refresh/delete work instead of holding a mutable borrow.
        if restarted { self.restart_pending.set(true); }
        if self.publishing.replace(true) { self.refresh_pending.set(true); return; }
        let mut state = self.icon_state.get();
        if self.restart_pending.replace(false) { state.taskbar_created(); }
        state.publish(&mut ShellIcon { worker:self, hwnd });
        self.icon_state.set(state);
        self.publishing.set(false);
        if self.refresh_pending.replace(false) { unsafe { PostMessageW(hwnd, REFRESH, 0, 0); } }
    }

    fn menu(&self, hwnd: HWND) {
        let snapshot = lock(&self.shared.tray).menu();
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() { return; }
        for item in &snapshot.items {
            let (flags, title) = match item.kind {
                ItemKind::DisabledLabel => (MF_DISABLED, true),
                ItemKind::Enabled => (MF_STRING, true),
                ItemKind::Grayed => (MF_GRAYED, true),
                ItemKind::Separator => (MF_SEPARATOR, false),
            };
            let mut text = item.text.clone();
            text.push(0);
            unsafe { AppendMenuW(menu, flags, item.id as usize, if title { text.as_ptr() } else { null() }); }
        }
        unsafe { SetMenuDefaultItem(menu, DEFAULT_MENU_ITEM, 0); }
        let mut cursor = POINT::default();
        unsafe { GetCursorPos(&mut cursor); SetForegroundWindow(hwnd); }
        let choice = unsafe { TrackPopupMenu(menu, TPM_RIGHTBUTTON|TPM_RETURNCMD|TPM_NONOTIFY,
            cursor.x, cursor.y, 0, hwnd, null()) };
        unsafe { DestroyMenu(menu); PostMessageW(hwnd, WM_NULL, 0, 0); }
        route(&mut NativeRoute(self), snapshot.route(choice as u32));
    }
}

struct ShellIcon<'a> { worker: &'a Worker, hwnd: HWND }
impl ShellIcon<'_> {
    fn info(&self) -> NOTIFYICONDATAW {
        let instance = unsafe { GetModuleHandleW(null()) };
        let mut icon = unsafe { LoadIconW(instance, 1usize as *const u16) };
        if icon.is_null() { icon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }; }
        let text = lock(&self.worker.shared.tray).shell_tooltip();
        let mut info = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd:self.hwnd, uID:1,
            uFlags:NIF_MESSAGE|NIF_ICON|NIF_TIP, uCallbackMessage:CALLBACK, hIcon:icon,
            ..NOTIFYICONDATAW::default()
        };
        info.szTip[..text.len()].copy_from_slice(&text);
        info
    }
}
impl IconHost for ShellIcon<'_> {
    fn own_icon(&mut self) -> bool {
        if let Some(handle) = self.worker.ownership.take() {
            self.worker.ownership.set(Some(handle));
            return true;
        }
        let handle = unsafe {
            SetLastError(0);
            CreateMutexW(null(), 0, self.worker.identity.owner.as_ptr())
        };
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let Ok(handle) = OwnedHandle::new(handle) else { return false; };
        if exists { return false; }
        self.worker.ownership.set(Some(handle));
        true
    }

    fn add_or_modify(&mut self, modification: bool) -> bool {
        let info = self.info();
        unsafe { Shell_NotifyIconW(if modification { NIM_MODIFY } else { NIM_ADD }, &info) != 0 }
    }

    fn delete_icon(&mut self) {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.info()); }
    }

    fn set_retry(&mut self, milliseconds: Option<u32>) {
        unsafe {
            if let Some(ms) = milliseconds { SetTimer(self.hwnd, ICON_TIMER, ms, None); }
            else { KillTimer(self.hwnd, ICON_TIMER); }
        }
    }
}

struct NativeRoute<'a>(&'a Worker);
impl RouteHost for NativeRoute<'_> {
    fn notify_picker(&mut self, notice: Notice) -> bool { self.0.identity.notify(notice) }
    fn launch_picker(&mut self) { self.0.identity.launch() }
    fn enqueue(&mut self, command: &'static str) { lock(&self.0.shared.tray).enqueue(command); }
    fn wake_owner(&mut self) { unsafe { PostThreadMessageW(self.0.owner, WM_NULL, 0, 0); } }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Pointer lifetime is bounded by Worker::create and DestroyWindow. Only
    // this window thread accesses Worker; reentry uses shared & plus Cell.
    if message == WM_NCCREATE && unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } == 0 {
        let Some(params) = (unsafe { (lparam as *const CREATESTRUCTW).as_ref() }) else { return 0; };
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, params.lpCreateParams as isize); }
    }
    let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Worker;
    if let Some(worker) = unsafe { pointer.as_ref() } {
        if worker.restart != 0 && message == worker.restart {
            worker.publish(hwnd, true);
            return 0;
        }
        match message {
            REFRESH | WM_TIMER => { worker.publish(hwnd, false); return 0; }
            CALLBACK => {
                match lparam as u32 {
                    WM_LBUTTONUP => route(&mut NativeRoute(worker), Route::OpenPicker),
                    WM_RBUTTONUP | WM_CONTEXTMENU => worker.menu(hwnd),
                    _ => {}
                }
                return 0;
            }
            WM_CLOSE => { unsafe { PostQuitMessage(0); } return 0; }
            WM_NCDESTROY => { unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); } }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
