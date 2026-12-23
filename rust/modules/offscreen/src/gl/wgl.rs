//! Hidden Windows WGL drawable and OpenGL 4.3 driver dispatch.
//! Port of platform/wgl.cpp at 0f116dcf5f874911bbeea8f7b94891472deda453.
//! This module owns offscreen context bootstrap only; it does not present behind icons.
use super::{glDisable, glGetError, glGetIntegerv, glGetString, load_gl, Handle, GL, GL_DITHER};
use std::{
    ffi::{c_char, c_void, CStr},
    mem,
    ptr::null_mut,
    sync::Mutex,
};

type WndProc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;
#[repr(C)]
struct WndClass {
    style: u32,
    proc: Option<WndProc>,
    cls_extra: i32,
    wnd_extra: i32,
    module: Handle,
    icon: Handle,
    cursor: Handle,
    brush: Handle,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
#[derive(Default)]
struct PixelFormat {
    size: u16,
    version: u16,
    flags: u32,
    pixel_type: u8,
    color_bits: u8,
    red_bits: u8,
    red_shift: u8,
    green_bits: u8,
    green_shift: u8,
    blue_bits: u8,
    blue_shift: u8,
    alpha_bits: u8,
    alpha_shift: u8,
    accum_bits: u8,
    accum_red: u8,
    accum_green: u8,
    accum_blue: u8,
    accum_alpha: u8,
    depth_bits: u8,
    stencil_bits: u8,
    aux_buffers: u8,
    layer_type: u8,
    reserved: u8,
    layer_mask: u32,
    visible_mask: u32,
    damage_mask: u32,
}
const _: () = assert!(mem::size_of::<PixelFormat>() == 40);
#[cfg(target_pointer_width = "64")]
const _: () = assert!(mem::size_of::<WndClass>() == 72);
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(mem::offset_of!(WndClass, proc) == 8);
    assert!(mem::offset_of!(WndClass, module) == 24);
    assert!(mem::offset_of!(WndClass, name) == 64);
    assert!(mem::offset_of!(PixelFormat, flags) == 4);
    assert!(mem::offset_of!(PixelFormat, pixel_type) == 8);
    assert!(mem::offset_of!(PixelFormat, color_bits) == 9);
    assert!(mem::offset_of!(PixelFormat, alpha_bits) == 16);
    assert!(mem::offset_of!(PixelFormat, layer_mask) == 28);
};

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetLastError() -> u32;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *const c_void;
}
#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClass) -> u16;
    fn DefWindowProcW(hwnd: Handle, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        module: Handle,
        params: Handle,
    ) -> Handle;
    fn GetDC(hwnd: Handle) -> Handle;
    fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    fn DestroyWindow(hwnd: Handle) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn ChoosePixelFormat(dc: Handle, p: *const PixelFormat) -> i32;
    fn DescribePixelFormat(dc: Handle, p: i32, size: u32, desc: *mut PixelFormat) -> i32;
    fn SetPixelFormat(dc: Handle, p: i32, desc: *const PixelFormat) -> i32;
}
#[link(name = "opengl32")]
extern "system" {
    fn wglCreateContext(dc: Handle) -> Handle;
    fn wglDeleteContext(ctx: Handle) -> i32;
    fn wglMakeCurrent(dc: Handle, ctx: Handle) -> i32;
    fn wglGetCurrentContext() -> Handle;
    fn wglGetProcAddress(name: *const c_char) -> *const c_void;
}
const NAME: [u16; 13] = [71, 108, 121, 112, 104, 102, 97, 108, 108, 46, 87, 71, 76];
const GL_DLL: [u16; 13] = [111, 112, 101, 110, 103, 108, 51, 50, 46, 100, 108, 108, 0];
const DOUBLEBUFFER: u32 = 1;
const DRAW_TO_WINDOW: u32 = 4;
const SUPPORT_GL: u32 = 0x20;
const CLASS_EXISTS: u32 = 1410;
const EXT_TOOLWINDOW: u32 = 0x80;
const EXT_NO_ACTIVATE: u32 = 0x08000000;
const POPUP: u32 = 0x80000000;
const OWN_DC: u32 = 0x20;
const CORE_ERR: &str = "Glyphfall needs desktop OpenGL 4.3 core with compute shaders";
static INITIALIZATION: Mutex<()> = Mutex::new(());

/// Drivers may return small invalid integers and -1 on a symbol miss.
fn proc_is_valid(p: *const c_void) -> bool {
    let p = p as usize;
    p > 3 && p != usize::MAX
}

pub(super) struct Context {
    anchor: Handle,
    dc: Handle,
    context: Handle,
}
impl Context {
    pub(super) fn new() -> Result<Self, String> {
        let mut out = Self {
            anchor: null_mut(),
            dc: null_mut(),
            context: null_mut(),
        };
        let _guard = INITIALIZATION
            .lock()
            .map_err(|_| "WGL initialization lock failed")?;
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let mut name = [0u16; 14];
            name[..13].copy_from_slice(&NAME);
            let empty = [0u16];
            let class = WndClass {
                style: OWN_DC,
                proc: Some(DefWindowProcW),
                cls_extra: 0,
                wnd_extra: 0,
                module,
                icon: null_mut(),
                cursor: null_mut(),
                brush: null_mut(),
                menu: std::ptr::null(),
                name: name.as_ptr(),
            };
            if RegisterClassW(&class) == 0 && GetLastError() != CLASS_EXISTS {
                return Err("Cannot register the WGL window class".into());
            }
            out.anchor = CreateWindowExW(
                EXT_TOOLWINDOW | EXT_NO_ACTIVATE,
                name.as_ptr(),
                empty.as_ptr(),
                POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                module,
                null_mut(),
            );
            if out.anchor.is_null() {
                return Err("Cannot allocate a hidden WGL drawable".into());
            }
            out.dc = GetDC(out.anchor);
            if out.dc.is_null() {
                return Err("Cannot allocate a hidden WGL drawable".into());
            }
            let mut p = PixelFormat {
                size: mem::size_of::<PixelFormat>() as u16,
                version: 1,
                flags: DRAW_TO_WINDOW | SUPPORT_GL | DOUBLEBUFFER,
                color_bits: 24,
                alpha_bits: 8,
                ..PixelFormat::default()
            };
            let format = ChoosePixelFormat(out.dc, &p);
            if format == 0
                || DescribePixelFormat(out.dc, format, u32::from(p.size), &mut p) == 0
                || p.flags & DOUBLEBUFFER == 0
                || SetPixelFormat(out.dc, format, &p) == 0
            {
                return Err("Cannot select a double-buffered WGL pixel format".into());
            }
            let legacy_error = "Desktop OpenGL 4.3 unavailable. Check the graphics driver.";
            out.context = wglCreateContext(out.dc);
            if out.context.is_null() || wglMakeCurrent(out.dc, out.context) == 0 {
                return Err(legacy_error.into());
            }
            let create = wglGetProcAddress(c"wglCreateContextAttribsARB".as_ptr());
            if !proc_is_valid(create) {
                return Err(legacy_error.into());
            }
            type Create = unsafe extern "system" fn(Handle, Handle, *const i32) -> Handle;
            let create = mem::transmute::<*const c_void, Create>(create);
            let attrs: [i32; 7] = [0x2091, 4, 0x2092, 3, 0x9126, 1, 0];
            let core = create(out.dc, null_mut(), attrs.as_ptr());
            if wglMakeCurrent(null_mut(), null_mut()) == 0 {
                if !core.is_null() {
                    wglDeleteContext(core);
                }
                return Err("Cannot release the temporary WGL context".into());
            }
            wglDeleteContext(out.context);
            out.context = core;
            if core.is_null() || wglMakeCurrent(out.dc, core) == 0 {
                return Err("Driver cannot create a desktop OpenGL 4.3 core context".into());
            }
            let opengl = GetModuleHandleW(GL_DLL.as_ptr());
            load_gl(|name| {
                let drv = wglGetProcAddress(name.as_ptr());
                if proc_is_valid(drv) {
                    drv
                } else if !opengl.is_null() {
                    let p = GetProcAddress(opengl, name.as_ptr());
                    if proc_is_valid(p) {
                        p
                    } else {
                        std::ptr::null()
                    }
                } else {
                    std::ptr::null()
                }
            })?;
            verify_driver()?;
            glDisable(GL_DITHER);
        }
        Ok(out)
    }
}
unsafe fn verify_driver() -> Result<(), String> {
    let (mut major, mut minor, mut profile, mut images, mut work_group) = (0, 0, 0, 0, 0);
    glGetIntegerv(0x821b, &mut major);
    glGetIntegerv(0x821c, &mut minor);
    glGetIntegerv(0x9126, &mut profile);
    glGetIntegerv(0x91bd, &mut images);
    glGetIntegerv(0x90eb, &mut work_group);
    let version = glGetString(0x1f02);
    if version.is_null()
        || CStr::from_ptr(version.cast())
            .to_bytes()
            .starts_with(b"OpenGL ES")
        || (major, minor) < (4, 3)
        || profile & 1 == 0
        || glGetString(0x1f01).is_null()
        || images < 1
        || work_group < 256
        || glGetError() != 0
    {
        return Err(CORE_ERR.into());
    }
    Ok(())
}
impl Drop for Context {
    fn drop(&mut self) {
        GL.with(|cell| cell.set(None));
        unsafe {
            if !self.context.is_null() {
                if wglGetCurrentContext() == self.context {
                    wglMakeCurrent(null_mut(), null_mut());
                }
                wglDeleteContext(self.context);
            }
            if !self.dc.is_null() {
                ReleaseDC(self.anchor, self.dc);
            }
            if !self.anchor.is_null() {
                DestroyWindow(self.anchor);
            }
        }
    }
}
