//! Native X11 EGL implementation of the pinned platform/desktop.cpp window context.
//! One context is kept current even when the drawable is removed.
use crate::{Egl, NonZeroSurface};
use std::{
    ffi::{c_char, c_void},
    marker::PhantomData,
    mem,
    ptr::{null, null_mut, NonNull},
    rc::Rc,
};
type Handle = *mut c_void;
#[link(name = "EGL")]
extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> Option<unsafe extern "C" fn()>;
    fn eglInitialize(d: Handle, major: *mut i32, minor: *mut i32) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglChooseConfig(
        d: Handle,
        a: *const i32,
        config: *mut Handle,
        count: i32,
        n: *mut i32,
    ) -> u32;
    fn eglCreateContext(d: Handle, config: Handle, share: Handle, a: *const i32) -> Handle;
    fn eglMakeCurrent(d: Handle, draw: Handle, read: Handle, ctx: Handle) -> u32;
    fn eglGetError() -> u32;
    fn eglGetConfigAttrib(d: Handle, config: Handle, attribute: i32, v: *mut i32) -> u32;
    fn eglCreateWindowSurface(d: Handle, config: Handle, win: u64, a: *const i32) -> Handle;
    fn eglGetCurrentSurface(which: i32) -> Handle;
    fn eglSwapInterval(d: Handle, interval: i32) -> u32;
    fn eglDestroySurface(d: Handle, s: Handle) -> u32;
    fn eglSwapBuffers(d: Handle, s: Handle) -> u32;
    fn eglDestroyContext(d: Handle, ctx: Handle) -> u32;
    fn eglTerminate(d: Handle) -> u32;
}
#[link(name = "GL")]
extern "C" {
    fn glBindFramebuffer(target: u32, framebuffer: u32);
    fn glDrawBuffer(mode: u32);
    fn glReadBuffer(mode: u32);
}
const WINDOW: i32 = 4;
const OPENGL_BIT: i32 = 8;
const EGL_NONE: i32 = 0x3038;
const PLATFORM_X11: u32 = 0x31d5;
const DRAW: i32 = 0x3059;
const EGL_OPENGL_API: u32 = 0x30a2;
const EGL_NATIVE_VISUAL_ID: i32 = 0x302e;
const GL_FRAMEBUFFER: u32 = 0x8d40;
const GL_BACK: u32 = 0x0405;
fn check(ok: bool, op: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("{op} (EGL error {})", unsafe { eglGetError() }))
    }
}
/// EGL display and one shared GL context; not Send, Sync or clonable.
pub struct DesktopEgl {
    display: Handle,
    config: Handle,
    context: Handle,
    _thread: PhantomData<Rc<()>>,
}
impl Default for DesktopEgl {
    fn default() -> Self {
        Self {
            display: null_mut(),
            config: null_mut(),
            context: null_mut(),
            _thread: PhantomData,
        }
    }
}
unsafe impl Egl for DesktopEgl {
    unsafe fn initialize(&mut self, native: NonNull<c_void>) -> Result<(), String> {
        if !self.display.is_null() {
            return Err("EGL display is already initialized".into());
        }
        unsafe {
            type GetPlatform = unsafe extern "C" fn(u32, Handle, *const i32) -> Handle;
            let get = eglGetProcAddress(c"eglGetPlatformDisplayEXT".as_ptr())
                .ok_or("Cannot initialize EGL display: missing eglGetPlatformDisplayEXT")?;
            let get = mem::transmute::<unsafe extern "C" fn(), GetPlatform>(get);
            self.display = get(PLATFORM_X11, native.as_ptr(), null());
            check(
                !self.display.is_null() && eglInitialize(self.display, null_mut(), null_mut()) != 0,
                "Cannot initialize EGL display",
            )?;
            check(
                eglBindAPI(EGL_OPENGL_API) != 0,
                "Desktop OpenGL unavailable",
            )?;
            let config_attrs = [
                0x3033, WINDOW, 0x3040, OPENGL_BIT, 0x3024, 8, 0x3023, 8, 0x3022, 8, EGL_NONE,
            ];
            let mut n = 0;
            check(
                eglChooseConfig(
                    self.display,
                    config_attrs.as_ptr(),
                    &mut self.config,
                    1,
                    &mut n,
                ) != 0
                    && n > 0,
                "Missing EGL window config",
            )?;
            let context_attrs = [0x3098, 4, 0x30fb, 3, 0x30fd, 1, EGL_NONE];
            self.context = eglCreateContext(
                self.display,
                self.config,
                null_mut(),
                context_attrs.as_ptr(),
            );
            check(!self.context.is_null(), "OpenGL 4.3 core context required")?;
        }
        self.bind(None)
    }
    unsafe fn visual_id(&mut self) -> Result<i32, String> {
        let mut id = 0;
        if unsafe { eglGetConfigAttrib(self.display, self.config, EGL_NATIVE_VISUAL_ID, &mut id) }
            == 0
        {
            Err("Missing EGL visual ID".into())
        } else {
            Ok(id)
        }
    }
    unsafe fn create_window_surface(&mut self, window: u64) -> Result<NonZeroSurface, String> {
        NonZeroSurface::new(unsafe {
            eglCreateWindowSurface(self.display, self.config, window, null())
        } as usize)
        .ok_or_else(|| "Cannot create X11 EGL surface".into())
    }
    unsafe fn bind(&mut self, surface: Option<NonZeroSurface>) -> Result<(), String> {
        let win = surface.map_or(0, NonZeroSurface::get) as Handle;
        unsafe {
            check(
                eglMakeCurrent(self.display, win, win, self.context) != 0,
                "Cannot bind desktop EGL surface",
            )?;
            if !win.is_null() {
                eglSwapInterval(self.display, 0);
                glBindFramebuffer(GL_FRAMEBUFFER, 0);
                glDrawBuffer(GL_BACK);
                glReadBuffer(GL_BACK);
            }
        }
        Ok(())
    }
    unsafe fn swap(&mut self, surface: Option<NonZeroSurface>) -> Result<(), String> {
        let win = surface.map_or(0, NonZeroSurface::get) as Handle;
        check(
            unsafe { eglSwapBuffers(self.display, win) } != 0,
            "Desktop presentation failed",
        )
    }
    unsafe fn release(&mut self, surface: NonZeroSurface) {
        let s = surface.get() as Handle;
        unsafe {
            if eglGetCurrentSurface(DRAW) == s {
                eglMakeCurrent(self.display, null_mut(), null_mut(), self.context);
            }
            eglDestroySurface(self.display, s);
        }
    }
    unsafe fn terminate(&mut self) {
        if self.display.is_null() {
            return;
        }
        unsafe {
            eglMakeCurrent(self.display, null_mut(), null_mut(), null_mut());
            if !self.context.is_null() {
                eglDestroyContext(self.display, self.context);
            }
            eglTerminate(self.display);
        }
        self.display = null_mut();
        self.context = null_mut();
        self.config = null_mut();
    }
}
impl Drop for DesktopEgl {
    fn drop(&mut self) {
        unsafe {
            self.terminate();
        }
    }
}
