// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows primary-monitor adapter. Compiled on x64; all test snapshots are synthetic.
use super::{included_class, lexical_path, wanted_names, Apps, Rect, Snapshot, Window};
use glyphfall_policy_recovery::Policy;
use std::{
    collections::BTreeMap,
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, POINT, RECT},
    Globalization::{LCMapStringEx, LCMAP_UPPERCASE},
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
        Gdi::{
            CombineRgn, CreateRectRgn, CreateRectRgnIndirect, DeleteObject, GetMonitorInfoW,
            GetRgnBox, GetWindowRgn, MonitorFromPoint, OffsetRgn, HRGN, MONITORINFO,
            MONITOR_DEFAULTTOPRIMARY, NULLREGION, RGN_AND, RGN_DIFF,
        },
    },
    Security::{EqualSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
            QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, GetWindow, GW_HWNDNEXT, GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow,
        GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        IsZoomed, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    },
};

pub fn key(path: &str) -> String {
    let path = lexical_path(path);
    let wide: Vec<_> = path.encode_utf16().collect();
    let Ok(len) = i32::try_from(wide.len()) else {
        return String::new();
    };
    if len == 0 {
        return String::new();
    }
    // The empty locale name is LOCALE_NAME_INVARIANT, not the user's locale.
    let locale = [0u16];
    let n = unsafe {
        LCMapStringEx(
            locale.as_ptr(),
            LCMAP_UPPERCASE,
            wide.as_ptr(),
            len,
            null_mut(),
            0,
            null(),
            null_mut(),
            0,
        )
    };
    if n <= 0 {
        return String::new();
    }
    let mut result = vec![0; n as usize];
    let n = unsafe {
        LCMapStringEx(
            locale.as_ptr(),
            LCMAP_UPPERCASE,
            wide.as_ptr(),
            len,
            result.as_mut_ptr(),
            n,
            null(),
            null_mut(),
            0,
        )
    };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16(&result[..n as usize]).unwrap_or_default()
}

struct Handle(HANDLE);
impl Handle {
    fn try_new(raw: HANDLE) -> Option<Self> {
        if raw.is_null() || raw == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(Self(raw))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
struct Region(HRGN);
impl Region {
    fn try_new(raw: HRGN) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}
impl Drop for Region {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DeleteObject(self.0) };
        }
    }
}

struct TokenUserData {
    // Store Win32's returned structure with native pointer alignment. Its SID
    // pointer is valid as long as this vector's allocation is alive.
    bytes: Vec<usize>,
}
impl TokenUserData {
    fn query(process: HANDLE) -> Option<Self> {
        let mut raw = null_mut();
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw) } == 0 {
            return None;
        }
        let token = Handle::try_new(raw)?;
        let mut bytes = 0u32;
        unsafe { GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut bytes) };
        let n = bytes as usize;
        if !(size_of::<TOKEN_USER>()..=4096).contains(&n) {
            return None;
        }
        let mut buffer = vec![0usize; n.div_ceil(size_of::<usize>())];
        if unsafe {
            GetTokenInformation(
                token.0,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                bytes,
                &mut bytes,
            )
        } == 0
        {
            return None;
        }
        Some(Self { bytes: buffer })
    }
    fn sid(&self) -> *mut core::ffi::c_void {
        unsafe { (*self.bytes.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
}
fn executable(process: HANDLE) -> String {
    let mut buffer = vec![0u16; 32768];
    let mut size = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) } == 0
        || size as usize > buffer.len()
    {
        return String::new();
    }
    String::from_utf16(&buffer[..size as usize]).map_or_else(|_| String::new(), |s| key(&s))
}

fn rect(value: RECT) -> Rect {
    Rect {
        left: value.left,
        top: value.top,
        right: value.right,
        bottom: value.bottom,
    }
}

fn behind_active_desktop(foreground: HWND, shell: HWND, primary: Rect) -> std::collections::BTreeSet<usize> {
    use super::desktop_stack::{below, is_desktop};
    if foreground.is_null() || shell.is_null() { return Default::default(); }
    // Most polls are during an app/game; avoid desktop-only queries in that path.
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(foreground, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
    if class != "Progman" && class != "WorkerW" { return Default::default(); }
    let mut fp = 0;
    let mut sp = 0;
    let mut frame = RECT::default();
    unsafe {
        GetWindowThreadProcessId(foreground, &mut fp);
        GetWindowThreadProcessId(shell, &mut sp);
    }
    let full = unsafe { GetWindowRect(foreground, &mut frame) } != 0
        && rect(frame).intersection(primary) == Some(primary);
    let defview = if class == "WorkerW" {
        let name: Vec<u16> = "SHELLDLL_DefView".encode_utf16().chain(Some(0)).collect();
        !unsafe { FindWindowExW(foreground, null_mut(), name.as_ptr(), null()) }.is_null()
    } else { false };
    if !is_desktop(foreground == shell, &class, fp != 0 && fp == sp, defview, full) {
        return Default::default();
    }
    below(foreground as usize, |h| unsafe { GetWindow(h as HWND, GW_HWNDNEXT) as usize })
}

struct Survey {
    below_desktop: std::collections::BTreeSet<usize>,
    apps: Apps,
    monitor: RECT,
    remaining: Option<Region>,
    foreground: HWND,
    shell: HWND,
    desktop: HWND,
    user: TokenUserData,
    pid: u32,
    session: u32,
    picker: String,
    // None is unknown, other user/session, a sibling picker, or our own PID.
    // No image or SID leaves this snapshot; failed checks never broaden scope.
    scoped: BTreeMap<u32, Option<String>>,
    accurate: bool,
}
impl Survey {
    fn image(&mut self, pid: u32) -> Option<&str> {
        self.scoped
            .entry(pid)
            .or_insert_with(|| {
                if pid == 0 || pid == self.pid {
                    return None;
                }
                let mut session = 0;
                if unsafe { ProcessIdToSessionId(pid, &mut session) } == 0
                    || session != self.session
                {
                    return None;
                }
                let process = Handle::try_new(unsafe {
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)
                })?;
                let other = TokenUserData::query(process.0)?;
                if other.sid().is_null() || unsafe { EqualSid(self.user.sid(), other.sid()) } == 0 {
                    return None;
                }
                let image = executable(process.0);
                if !image.is_empty() && image == self.picker {
                    return None;
                }
                Some(image)
            })
            .as_deref()
    }

    fn window(&mut self, hwnd: HWND) {
        if self.below_desktop.contains(&(hwnd as usize)) { return; }
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        if hwnd == self.desktop
            || hwnd == self.shell
            || unsafe { IsWindowVisible(hwnd) } == 0
            || unsafe { IsIconic(hwnd) } != 0
            || ex & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW) != 0
        {
            return;
        }
        let mut cloaked = 0u32;
        unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                size_of::<u32>() as u32,
            )
        };
        if cloaked != 0 {
            return;
        }
        let mut class = [0u16; 256];
        let n =
            unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) }.max(0) as usize;
        if String::from_utf16(&class[..n]).is_ok_and(|name| !included_class(&name)) {
            return;
        }

        let mut frame = RECT::default();
        if unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut frame as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            )
        } < 0
            && unsafe { GetWindowRect(hwnd, &mut frame) } == 0
        {
            return;
        }
        let monitor = rect(self.monitor);
        let frame_rect = rect(frame);
        if frame_rect.intersection(monitor).is_none() {
            return;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if self.image(pid).is_none() {
            return;
        }
        let window = Window {
            pid,
            frame: frame_rect,
            focused: hwnd == self.foreground,
            zoomed: unsafe { IsZoomed(hwnd) } != 0,
            caption: unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32 & WS_CAPTION
                == WS_CAPTION,
        };
        if self.apps.window(window, monitor) && self.accurate {
            let Some(opaque) = Region::try_new(unsafe { CreateRectRgnIndirect(&frame) }) else {
                self.accurate = false;
                return;
            };
            let Some(shape) = Region::try_new(unsafe { CreateRectRgn(0, 0, 0, 0) }) else {
                self.accurate = false;
                return;
            };
            let mut outer = RECT::default();
            if unsafe { GetWindowRgn(hwnd, shape.0) } != 0
                && unsafe { GetWindowRect(hwnd, &mut outer) } != 0
                && (unsafe { OffsetRgn(shape.0, outer.left, outer.top) } == 0
                    || unsafe { CombineRgn(opaque.0, opaque.0, shape.0, RGN_AND) } == 0)
            {
                self.accurate = false;
                return;
            }
            self.accurate = self
                .remaining
                .as_ref()
                .is_some_and(|r| (unsafe { CombineRgn(r.0, r.0, opaque.0, RGN_DIFF) }) != 0);
        }
    }

    fn include_background(&mut self, policy: &Policy) {
        let names = wanted_names(policy);
        // No background scan unless an enabled rule exists. Probe only a
        // matching basename in our own session, using read-only token access.
        if names.is_empty() {
            return;
        }
        let Some(proc) =
            Handle::try_new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) })
        else {
            return;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = unsafe { Process32FirstW(proc.0, &mut entry) } != 0;
        while next {
            let n = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            if let Ok(name) = String::from_utf16(&entry.szExeFile[..n]) {
                let name = key(&name);
                if names.contains(name.as_str()) {
                    let pid = entry.th32ProcessID;
                    if let Some(path) = self.image(pid).map(str::to_owned) {
                        self.apps.background(pid, name, path);
                    }
                }
            }
            next = unsafe { Process32NextW(proc.0, &mut entry) } != 0;
        }
    }
}

unsafe extern "system" fn visit(window: HWND, context: LPARAM) -> i32 {
    // EnumWindows invokes synchronously on this thread and retains no pointer.
    // Return FALSE rather than unwind through the Win32 callback boundary.
    std::panic::catch_unwind(|| unsafe { (&mut *(context as *mut Survey)).window(window) }).is_ok()
        as i32
}
pub fn sample(policy: &Policy) -> Snapshot {
    let pid = unsafe { GetCurrentProcessId() };
    let mut session = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut session) } == 0 {
        return Snapshot::default();
    }
    let Some(user) = TokenUserData::query(unsafe { GetCurrentProcess() }) else {
        return Snapshot::default();
    };
    if user.sid().is_null() {
        return Snapshot::default();
    }
    let picker = std::env::current_exe()
        .ok()
        .and_then(|p| p.with_file_name("glyphfall-gui.exe").to_str().map(key))
        .unwrap_or_default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let primary = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let have_monitor = !primary.is_null() && unsafe { GetMonitorInfoW(primary, &mut monitor) } != 0;
    let foreground = unsafe { GetForegroundWindow() };
    let shell = unsafe { GetShellWindow() };
    let mut s = Survey {
        below_desktop: if have_monitor { behind_active_desktop(foreground, shell, rect(monitor.rcMonitor)) } else { Default::default() },
        monitor: monitor.rcMonitor,
        apps: Apps::default(),
        remaining: if have_monitor {
            Region::try_new(unsafe { CreateRectRgnIndirect(&monitor.rcWork) })
        } else {
            None
        },
        foreground,
        shell,
        desktop: unsafe { GetDesktopWindow() },
        user,
        pid,
        session,
        picker,
        scoped: BTreeMap::new(),
        accurate: have_monitor,
    };
    let ok =
        have_monitor && unsafe { EnumWindows(Some(visit), (&mut s as *mut Survey) as LPARAM) } != 0;
    let covered = ok
        && s.accurate
        && s.remaining.as_ref().is_some_and(|r| {
            let mut bounds = RECT::default();
            (unsafe { GetRgnBox(r.0, &mut bounds) }) == NULLREGION
        });
    s.include_background(policy);
    s.apps.finish(covered)
}
