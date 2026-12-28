// SPDX-License-Identifier: GPL-3.0-or-later
//! x64 wallpaper surface adapter. The default path copies BGRA to the Explorer
//! child. Direct presentation temporarily binds the private context to that child.
use super::*;
#[cfg(feature = "direct-wgl")]
#[path = "direct.rs"]
mod direct;
use core::ffi::c_void;
use glyphfall_win_shell::{discover, native::Win32, Shell};
use std::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    ptr::null_mut,
    rc::Rc,
    time::Instant,
};

type H = *mut c_void;
const ZERO: H = null_mut();
const BOTTOM: H = 1 as H;
const WM_NCCREATE: u32 = 0x81;
const WM_DESTROY: u32 = 2;
const WM_PAINT: u32 = 0xf;
const WM_ERASEBKGND: u32 = 0x14;
const WM_NCHITTEST: u32 = 0x84;
const WM_MOUSEACTIVATE: u32 = 0x21;
const WM_CLOSE: u32 = 0x10;
const WM_QUIT: u32 = 0x12;
const WM_DISPLAYCHANGE: u32 = 0x7e;
const POSITION: u32 = 0x0010 | 0x0200;
const SHOW_POSITION: u32 = POSITION | 0x0040 | 0x0001 | 0x0002;
const LAYERED_CHILD: u32 = 0x80 | 0x0800_0000 | 0x20 | 4 | 0x80000;
const CHILD: u32 = 0x4000_0000 | 0x0800_0000 | 0x0400_0000 | 0x0200_0000;
const GWLP_USERDATA: i32 = -21;
#[repr(C)]
struct WindowClass {
    style: u32,
    proc: Option<unsafe extern "system" fn(H, u32, usize, isize) -> isize>,
    class_extra: i32,
    window_extra: i32,
    instance: H,
    icon: H,
    cursor: H,
    bg: H,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: H,
    message: u32,
    w: usize,
    l: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Bitmap {
    header: DibHeader,
    color: [u8; 4],
}
#[repr(C)]
struct Monitor {
    size: u32,
    monitor: Rect,
    work: Rect,
    flags: u32,
}
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn SetWindowLongPtrW(w: H, n: i32, v: isize) -> isize;
    fn GetWindowLongPtrW(w: H, n: i32) -> isize;
    fn DefWindowProcW(w: H, msg: u32, a: usize, b: isize) -> isize;
    fn RegisterWindowMessageW(s: *const u16) -> u32;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: H,
        menu: H,
        module: H,
        params: H,
    ) -> H;
    fn DestroyWindow(w: H) -> i32;
    fn LoadCursorW(m: H, name: *const u16) -> H;
    fn SetLayeredWindowAttributes(w: H, key: u32, alpha: u8, flags: u32) -> i32;
    fn SetWindowPos(w: H, after: H, x: i32, y: i32, wid: i32, hei: i32, flags: u32) -> i32;
    fn ShowWindow(w: H, action: i32) -> i32;
    fn GetWindowThreadProcessId(w: H, pid: *mut u32) -> u32;
    fn MapWindowPoints(src: H, dst: H, points: *mut Point, count: u32) -> i32;
    fn IsWindowVisible(w: H) -> i32;
    fn IsIconic(w: H) -> i32;
    fn MonitorFromPoint(p: Point, flags: u32) -> H;
    fn GetMonitorInfoW(m: H, info: *mut Monitor) -> i32;
    fn SetThreadDpiAwarenessContext(ctx: H) -> H;
    fn GetDC(h: H) -> H;
    fn ReleaseDC(h: H, dc: H) -> i32;
    fn ValidateRect(w: H, b: *const Rect) -> i32;
    fn MsgWaitForMultipleObjectsEx(
        n: u32,
        handles: *const H,
        timeout: u32,
        wake: u32,
        flags: u32,
    ) -> u32;
    fn PeekMessageW(out: *mut Msg, w: H, min: u32, max: u32, flags: u32) -> i32;
    fn TranslateMessage(m: *const Msg) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(s: *const u16) -> H;
    fn GetCurrentThreadId() -> u32;
    fn GetLastError() -> u32;
    fn SetLastError(e: u32);
    fn CreateWaitableTimerExW(attrs: H, name: *const u16, flags: u32, access: u32) -> H;
    fn SetWaitableTimer(timer: H, due: *const i64, period: i32, cb: H, arg: H, resume: i32) -> i32;
    fn CloseHandle(h: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn SetDIBitsToDevice(
        dc: H,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        sx: i32,
        sy: i32,
        first: u32,
        lines: u32,
        bytes: *const c_void,
        info: *const Bitmap,
        color: u32,
    ) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn win_error(prefix: &str) -> String {
    format!("{prefix} (Windows error {})", unsafe { GetLastError() })
}

struct Inbox {
    current: Cell<H>,
    watcher: Cell<H>,
    taskbar: u32,
    events: RefCell<Vec<(H, Event)>>,
}
impl Inbox {
    fn post(&self, w: H, event: Event) {
        self.events.borrow_mut().push((w, event));
    }
}
unsafe extern "system" fn wnd_proc(w: H, msg: u32, a: usize, b: isize) -> isize {
    if msg == WM_NCCREATE {
        // lpCreateParams is the first field of CREATESTRUCTW.
        let inner = unsafe { *(b as *const *mut Inbox) };
        unsafe { SetWindowLongPtrW(w, GWLP_USERDATA, inner as isize) };
    }
    let p = unsafe { GetWindowLongPtrW(w, GWLP_USERDATA) } as *const Inbox;
    if let Some(p) = unsafe { p.as_ref() } {
        if msg == WM_DISPLAYCHANGE && w == p.watcher.get() {
            let child = p.current.get();
            // Do not hide a recycled handle while a shell restart is pending.
            if !child.is_null()
                && unsafe { GetWindowThreadProcessId(child, null_mut()) }
                    == unsafe { GetCurrentThreadId() }
                && unsafe { GetWindowLongPtrW(child, GWLP_USERDATA) } == p as *const Inbox as isize
            {
                unsafe { ShowWindow(child, 0) };
            }
            p.post(w, Event::Display);
        } else if (msg == 0x2e0
            || msg == 0x218
            || msg == 0x1a
            || (p.taskbar != 0 && msg == p.taskbar))
            && (w == p.watcher.get() || w == p.current.get())
        {
            p.post(w, Event::ShellOrSettings);
        }
        if w == p.current.get() {
            match msg {
                WM_NCHITTEST => return -1,
                WM_MOUSEACTIVATE => return 3,
                WM_ERASEBKGND => return 1,
                WM_PAINT => {
                    unsafe { ValidateRect(w, core::ptr::null()) };
                    p.post(w, Event::Paint);
                    return 0;
                }
                WM_CLOSE => return 0,
                WM_DESTROY => p.post(w, Event::SurfaceDestroyed),
                _ => {}
            }
        }
    }
    unsafe { DefWindowProcW(w, msg, a, b) }
}

/// A submission to the owned desktop child. Direct and fallback callbacks
/// draw the same completed frame, without advancing playback twice.
pub enum BgraFrame<'a> {
    #[cfg(feature = "direct-wgl")]
    Direct {
        draw: &'a mut dyn FnMut() -> Result<(), String>,
        fallback: &'a mut dyn FnMut(&mut [u8]) -> Result<(), String>,
    },
    Bytes(&'a [u8]),
    Readback(&'a mut dyn FnMut(&mut [u8]) -> Result<(), String>),
}
pub struct Native {
    start: Instant,
    inbox: Box<Inbox>,
    window: H,
    shell: Shell,
    bitmap: Option<Bitmap>,
    pixels: Vec<u8>,
    #[cfg(feature = "direct-wgl")]
    direct: bool,
    #[cfg(feature = "direct-wgl")]
    disabled: bool,
    timer: H,
    module: H,
    _thread: PhantomData<Rc<()>>,
}
impl Native {
    /// GDI consumes the readback synchronously. The already presented desktop
    /// surface remains visible; a future paint requests a fresh submission.
    pub fn release_readback(&mut self) {
        self.pixels = Vec::new();
    }
    pub fn new() -> Result<Self, String> {
        if unsafe { SetThreadDpiAwarenessContext(-4isize as H) }.is_null() {
            return Err(win_error("Per-monitor DPI awareness is unavailable"));
        }
        let module = unsafe { GetModuleHandleW(core::ptr::null()) };
        let class = wide("Glyphfall.Presentation");
        let taskbar = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
        let mut n = Self {
            start: Instant::now(),
            inbox: Box::new(Inbox {
                current: Cell::new(ZERO),
                watcher: Cell::new(ZERO),
                taskbar,
                events: RefCell::new(Vec::new()),
            }),
            window: ZERO,
            shell: Shell::default(),
            bitmap: None,
            pixels: Vec::new(),
            #[cfg(feature = "direct-wgl")]
            direct: false,
            #[cfg(feature = "direct-wgl")]
            disabled: false,
            timer: ZERO,
            module,
            _thread: PhantomData,
        };
        let wc = WindowClass {
            style: 0,
            proc: Some(wnd_proc),
            class_extra: 0,
            window_extra: 0,
            instance: module,
            icon: ZERO,
            cursor: unsafe { LoadCursorW(ZERO, 32512 as *const u16) },
            bg: ZERO,
            menu: core::ptr::null(),
            name: class.as_ptr(),
        };
        if unsafe { RegisterClassW(&wc) } == 0 && unsafe { GetLastError() } != 1410 {
            return Err(win_error("Cannot register Glyphfall presentation class"));
        }
        let watcher = unsafe {
            CreateWindowExW(
                0x80 | 0x0800_0000,
                class.as_ptr(),
                wide("").as_ptr(),
                0x8000_0000,
                0,
                0,
                0,
                0,
                ZERO,
                ZERO,
                module,
                (&mut *n.inbox as *mut Inbox).cast(),
            )
        };
        if watcher.is_null() {
            return Err(win_error("Cannot listen for Windows display changes"));
        }
        n.inbox.watcher.set(watcher);
        n.timer = unsafe { CreateWaitableTimerExW(ZERO, core::ptr::null(), 2, 0x0010_0002) };
        Ok(n)
    }
    fn owned(&self) -> bool {
        !self.window.is_null()
            && unsafe { GetWindowThreadProcessId(self.window, null_mut()) }
                == unsafe { GetCurrentThreadId() }
            && unsafe { GetWindowLongPtrW(self.window, GWLP_USERDATA) }
                == (&*self.inbox as *const Inbox) as isize
    }
    fn stack_after(&self) -> H {
        if self.shell.raised() {
            self.shell.icons as H
        } else {
            BOTTOM
        }
    }
}
impl Platform for Native {
    type Frame<'a> = BgraFrame<'a>;
    fn now(&self) -> i64 {
        self.start.elapsed().as_nanos().min(i64::MAX as u128) as i64
    }
    fn bounds(&self) -> Rect {
        let mut m = Monitor {
            size: core::mem::size_of::<Monitor>() as u32,
            monitor: Rect::default(),
            work: Rect::default(),
            flags: 0,
        };
        let handle = unsafe { MonitorFromPoint(Point { x: 0, y: 0 }, 1) };
        if unsafe { GetMonitorInfoW(handle, &mut m) } != 0 && m.flags & 1 != 0 {
            m.monitor
        } else {
            Rect::default()
        }
    }
    fn has_window(&self) -> bool {
        !self.window.is_null()
    }
    fn valid(&self, b: Rect) -> bool {
        self.shell.valid(&Win32, self.window as usize, b)
    }
    fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.window) != 0 }
    }
    fn iconic(&self) -> bool {
        unsafe { IsIconic(self.window) != 0 }
    }
    fn release_surface(&mut self) {
        self.window = ZERO;
        self.inbox.current.set(ZERO);
        self.bitmap = None;
        #[cfg(feature = "direct-wgl")]
        {
            self.direct = false;
        }
        self.pixels = Vec::new();
    }
    fn detach(&mut self) -> bool {
        let old = self.window;
        let destroyed = self.owned() && unsafe { DestroyWindow(old) } != 0;
        if destroyed {
            self.inbox
                .events
                .borrow_mut()
                .retain(|(w, e)| *w != old || *e != Event::SurfaceDestroyed);
        }
        self.release_surface();
        self.shell = Shell::default();
        destroyed
    }
    fn hide_window(&mut self) {
        if self.owned() {
            unsafe { ShowWindow(self.window, 0) };
        }
    }
    fn create(&mut self, bounds: Rect, size: Size, diagnostic: bool) -> bool {
        if diagnostic {
            return false;
        } // The native binding only supports desktop surfaces.
        self.shell = discover(&mut Win32, bounds);
        if self.shell.parent == 0 {
            return false;
        }
        let mut client = bounds;
        unsafe { SetLastError(0) };
        let parent = self.shell.parent as H;
        if unsafe { MapWindowPoints(ZERO, parent, (&mut client as *mut Rect).cast(), 2) } == 0
            && unsafe { GetLastError() } != 0
        {
            return false;
        }
        let (w, h) = size;
        self.window = unsafe {
            CreateWindowExW(
                LAYERED_CHILD,
                wide("Glyphfall.Presentation").as_ptr(),
                wide("Glyphfall").as_ptr(),
                CHILD,
                client.left,
                client.top,
                w,
                h,
                parent,
                ZERO,
                self.module,
                (&mut *self.inbox as *mut Inbox).cast(),
            )
        };
        self.inbox.current.set(self.window);
        if self.window.is_null()
            || unsafe { SetLayeredWindowAttributes(self.window, 0, 255, 2) } == 0
            || unsafe {
                SetWindowPos(
                    self.window,
                    self.stack_after(),
                    client.left,
                    client.top,
                    w,
                    h,
                    POSITION,
                )
            } == 0
            || !self.valid(bounds)
        {
            return false;
        }
        let Some((header, _)) = DibHeader::for_bgra(size) else {
            return false;
        };
        self.bitmap = Some(Bitmap {
            header,
            color: [0; 4],
        });
        true
    }
    fn copy(&mut self, f: BgraFrame<'_>) -> Result<(), String> {
        #[cfg(feature = "direct-wgl")]
        let f = match f {
            BgraFrame::Direct { draw, fallback } => {
                if !self.disabled && self.owned() && direct::blit(self.window, draw)? {
                    if !self.direct {
                        eprintln!("Glyphfall direct WGL presentation");
                    }
                    self.direct = true;
                    self.release_readback();
                    return Ok(());
                }
                self.disabled = true;
                self.direct = false;
                BgraFrame::Readback(fallback)
            }
            other => {
                self.direct = false;
                other
            }
        };
        let bitmap = self.bitmap.as_ref().ok_or("Missing desktop bitmap")?;
        let (_, len) = DibHeader::for_bgra((bitmap.header.width, bitmap.header.height))
            .ok_or("Invalid desktop BGRA dimensions")?;
        if self.pixels.len() < len {
            self.pixels
                .try_reserve_exact(len - self.pixels.len())
                .map_err(|_| "Cannot allocate desktop BGRA readback")?;
        }
        self.pixels.resize(len, 0);
        match f {
            BgraFrame::Bytes(bytes) if bytes.len() == self.pixels.len() => {
                self.pixels.copy_from_slice(bytes);
                Ok(())
            }
            BgraFrame::Bytes(_) => Err("Invalid desktop BGRA byte length".into()),
            #[cfg(feature = "direct-wgl")]
            BgraFrame::Direct { .. } => unreachable!(),
            BgraFrame::Readback(read) => read(&mut self.pixels),
        }
    }
    fn diagnostic_submit(&mut self, _: BgraFrame<'_>) -> Result<(), String> {
        Err("Diagnostic window is not supported by this adapter".into())
    }
    fn publish(&mut self, (w, h): Size, diagnostic: bool) -> bool {
        #[cfg(feature = "direct-wgl")]
        if self.direct {
            let ok = !diagnostic && self.owned() && direct::publish(self.window);
            if !ok {
                self.disabled = true;
            }
            return ok;
        }
        let Some(ref bitmap) = self.bitmap else {
            return false;
        };
        if diagnostic
            || !self.owned()
            || DibHeader::for_bgra((w, h)).is_none_or(|(_, len)| self.pixels.len() != len)
        {
            return false;
        }
        let dc = unsafe { GetDC(self.window) };
        if dc.is_null() {
            return false;
        }
        let rows = unsafe {
            SetDIBitsToDevice(
                dc,
                0,
                0,
                w as u32,
                h as u32,
                0,
                0,
                0,
                h as u32,
                self.pixels.as_ptr().cast(),
                bitmap,
                0,
            )
        };
        unsafe { ReleaseDC(self.window, dc) };
        rows == h
    }
    fn show(&mut self, diagnostic: bool) -> bool {
        !diagnostic
            && unsafe { SetWindowPos(self.window, self.stack_after(), 0, 0, 0, 0, SHOW_POSITION) }
                != 0
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        self.detach();
        let w = self.inbox.watcher.get();
        if !w.is_null() {
            unsafe { DestroyWindow(w) };
        }
        if !self.timer.is_null() {
            unsafe { CloseHandle(self.timer) };
        }
    }
}

impl Presentation<Native> {
    pub fn desktop() -> Result<Self, String> {
        Ok(Self::new(Native::new()?, false))
    }
    /// Refresh and dispatch up to 128 pending Windows messages.
    ///
    /// # Safety
    /// A nonzero control handle other than INVALID_HANDLE_VALUE must be a live waitable
    /// HANDLE owned by the caller for the duration of this call.
    /// Returns false on WM_QUIT rather than forcibly terminating the embedding program.
    pub unsafe fn dispatch(&mut self, control: usize, timeout_ms: i32) -> Result<bool, String> {
        self.refresh();
        let delay = self.dispatch_delay_ms(timeout_ms);
        let mut handles = [control as H, ZERO];
        let mut count = usize::from(control != 0 && control != usize::MAX);
        let mut timeout = delay as u32;
        let timer = self.platform.timer;
        if !timer.is_null() && (1..200).contains(&delay) {
            let due = -10_000 * i64::from(delay);
            if unsafe { SetWaitableTimer(timer, &due, 0, ZERO, ZERO, 0) } != 0 {
                handles[count] = timer;
                count += 1;
                timeout = u32::MAX;
            }
        }
        if unsafe {
            MsgWaitForMultipleObjectsEx(count as u32, handles.as_ptr(), timeout, 0x1cff, 4)
        } == u32::MAX
        {
            return Err(win_error("Wait for desktop events"));
        }
        let mut running = true;
        for _ in 0..128 {
            let mut m = Msg::default();
            if unsafe { PeekMessageW(&mut m, ZERO, 0, 0, 1) } == 0 {
                break;
            }
            if m.message == WM_QUIT {
                running = false;
                break;
            }
            unsafe {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        let events = self.platform.inbox.events.take();
        for (w, e) in events {
            if w == self.platform.inbox.watcher.get() || w == self.platform.window {
                self.event(e);
            }
        }
        Ok(running)
    }
}

const _: () = {
    assert!(core::mem::size_of::<WindowClass>() == 72);
    assert!(core::mem::offset_of!(WindowClass, proc) == 8);
    assert!(core::mem::offset_of!(WindowClass, instance) == 24);
    assert!(core::mem::offset_of!(WindowClass, name) == 64);
    assert!(core::mem::size_of::<Msg>() == 48);
    assert!(core::mem::offset_of!(Msg, message) == 8);
    assert!(core::mem::offset_of!(Msg, w) == 16);
    assert!(core::mem::offset_of!(Msg, x) == 36);
    assert!(core::mem::size_of::<Monitor>() == 40);
    assert!(core::mem::offset_of!(Monitor, monitor) == 4);
    assert!(core::mem::offset_of!(Monitor, flags) == 36);
    assert!(core::mem::size_of::<Point>() == 8);
    assert!(core::mem::size_of::<Rect>() == 16);
    assert!(core::mem::size_of::<DibHeader>() == 40);
    assert!(core::mem::offset_of!(DibHeader, height) == 8);
    assert!(core::mem::offset_of!(DibHeader, compression) == 16);
    assert!(core::mem::size_of::<Bitmap>() == 44);
    assert!(core::mem::offset_of!(Bitmap, color) == 40);
};
