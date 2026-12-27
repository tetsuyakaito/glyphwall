// SPDX-License-Identifier: GPL-3.0-or-later
//! x64 Win32 adapter. No HWNDs are owned, created, or destroyed here.
use super::{ChildClass, Handle, Rect, Windows};
type H = *mut core::ffi::c_void;
const NULL: H = core::ptr::null_mut();
#[link(name = "user32")]
extern "system" {
    fn GetShellWindow() -> H;
    fn FindWindowW(c: *const u16, t: *const u16) -> H;
    fn GetTopWindow(w: H) -> H;
    fn GetWindow(w: H, cmd: u32) -> H;
    fn GetParent(w: H) -> H;
    fn GetWindowThreadProcessId(w: H, p: *mut u32) -> u32;
    fn IsWindowVisible(w: H) -> i32;
    fn GetWindowRect(w: H, p: *mut Rect) -> i32;
    fn GetClassNameW(w: H, p: *mut u16, n: i32) -> i32;
    fn GetWindowLongPtrW(w: H, index: i32) -> isize;
    fn FindWindowExW(p: H, after: H, c: *const u16, t: *const u16) -> H;
    fn SendMessageTimeoutW(
        w: H,
        msg: u32,
        wp: usize,
        lp: isize,
        flags: u32,
        ms: u32,
        result: *mut usize,
    ) -> isize;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub struct Win32;
impl Windows for Win32 {
    fn shell(&self) -> Handle {
        unsafe { GetShellWindow() as Handle }
    }
    fn progman(&self) -> Handle {
        unsafe { FindWindowW(wide("Progman").as_ptr(), core::ptr::null()) as Handle }
    }
    fn process(&self) -> u32 {
        unsafe { GetCurrentProcessId() }
    }
    fn owner(&self, w: Handle) -> u32 {
        let mut p = 0;
        unsafe { GetWindowThreadProcessId(w as H, &mut p) };
        p
    }
    fn top(&self) -> Handle {
        unsafe { GetTopWindow(NULL) as Handle }
    }
    fn next(&self, w: Handle) -> Handle {
        unsafe { GetWindow(w as H, 2) as Handle }
    }
    fn parent(&self, w: Handle) -> Handle {
        unsafe { GetParent(w as H) as Handle }
    }
    fn visible(&self, w: Handle) -> bool {
        unsafe { IsWindowVisible(w as H) != 0 }
    }
    fn rect(&self, w: Handle) -> Option<Rect> {
        let mut r = Rect::default();
        (unsafe { GetWindowRect(w as H, &mut r) } != 0).then_some(r)
    }
    fn worker(&self, w: Handle) -> bool {
        let mut buf = [0u16; 32];
        let n = unsafe { GetClassNameW(w as H, buf.as_mut_ptr(), 32) };
        n == 7 && buf[..7].iter().copied().eq("WorkerW".encode_utf16())
    }
    fn layered(&self, w: Handle) -> bool {
        (unsafe { GetWindowLongPtrW(w as H, -20) } & 0x80000) != 0
    }
    fn child(&self, p: Handle, c: ChildClass) -> Handle {
        let c = wide(if c == ChildClass::Icons {
            "SHELLDLL_DefView"
        } else {
            "WorkerW"
        });
        unsafe { FindWindowExW(p as H, NULL, c.as_ptr(), core::ptr::null()) as Handle }
    }
    fn split(&mut self, p: Handle, phase: isize) -> bool {
        let mut result = 0;
        (unsafe { SendMessageTimeoutW(p as H, 0x052c, 0xd, phase, 0x2 | 0x20, 300, &mut result) })
            != 0
    }
}
