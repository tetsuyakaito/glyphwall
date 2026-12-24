//! Display-owned, parked OpenGL context. Native tests substitute every EGL call.
use crate::api::P;
use std::{
    ffi::c_char,
    mem,
    ptr::{null, null_mut},
};
#[link(name = "EGL")]
extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> Option<unsafe extern "C" fn()>;
    fn eglInitialize(d: P, major: *mut i32, minor: *mut i32) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglChooseConfig(d: P, a: *const i32, config: *mut P, n: i32, count: *mut i32) -> u32;
    fn eglCreateContext(d: P, config: P, share: P, a: *const i32) -> P;
    fn eglMakeCurrent(d: P, draw: P, read: P, ctx: P) -> u32;
    fn eglGetError() -> u32;
    fn eglCreateWindowSurface(d: P, config: P, win: P, a: *const i32) -> P;
    fn eglGetCurrentSurface(which: i32) -> P;
    fn eglSwapInterval(d: P, interval: i32) -> u32;
    fn eglDestroySurface(d: P, s: P) -> u32;
    fn eglSwapBuffers(d: P, s: P) -> u32;
    fn eglDestroyContext(d: P, ctx: P) -> u32;
    fn eglTerminate(d: P) -> u32;
}
#[link(name = "GL")]
extern "C" {
    fn glBindFramebuffer(target: u32, framebuffer: u32);
    fn glDrawBuffer(mode: u32);
    fn glReadBuffer(mode: u32);
}
fn check(ok: bool, name: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("{name} (EGL error {})", unsafe { eglGetError() }))
    }
}
#[derive(Default)]
pub struct Egl {
    display: P,
    config: P,
    context: P,
}
impl Egl {
    pub unsafe fn initialize(&mut self, display: P) -> Result<(), String> {
        type Get = unsafe extern "C" fn(u32, P, *const i32) -> P;
        let f = eglGetProcAddress(c"eglGetPlatformDisplayEXT".as_ptr())
            .ok_or("Cannot initialize EGL display: missing eglGetPlatformDisplayEXT")?;
        let f = mem::transmute::<unsafe extern "C" fn(), Get>(f);
        self.display = f(0x31d8, display, null());
        check(
            !self.display.is_null() && eglInitialize(self.display, null_mut(), null_mut()) != 0,
            "Cannot initialize EGL display",
        )?;
        check(eglBindAPI(0x30a2) != 0, "Desktop OpenGL unavailable")?;
        let mut n = 0;
        check(
            eglChooseConfig(
                self.display,
                [
                    0x3033, 4, 0x3040, 8, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3038,
                ]
                .as_ptr(),
                &mut self.config,
                1,
                &mut n,
            ) != 0
                && n > 0,
            "Missing EGL window config",
        )?;
        self.context = eglCreateContext(
            self.display,
            self.config,
            null_mut(),
            [0x3098, 4, 0x30fb, 3, 0x30fd, 1, 0x3038].as_ptr(),
        );
        check(!self.context.is_null(), "OpenGL 4.3 core context required")?;
        self.bind(null_mut())
    }
    pub unsafe fn create(&mut self, p: P) -> Result<P, String> {
        let target = eglCreateWindowSurface(self.display, self.config, p, null());
        if target.is_null() {
            Err("Cannot create Wayland EGL surface".into())
        } else {
            Ok(target)
        }
    }
    pub unsafe fn bind(&mut self, s: P) -> Result<(), String> {
        check(
            eglMakeCurrent(self.display, s, s, self.context) != 0,
            "Cannot bind desktop EGL surface",
        )?;
        if !s.is_null() {
            eglSwapInterval(self.display, 0);
            glBindFramebuffer(0x8d40, 0);
            glDrawBuffer(0x0405);
            glReadBuffer(0x0405);
        }
        Ok(())
    }
    pub unsafe fn swap(&mut self, s: P) -> Result<(), String> {
        check(
            eglSwapBuffers(self.display, s) != 0,
            "Desktop presentation failed",
        )
    }
    pub unsafe fn release(&mut self, s: P) {
        if !s.is_null() {
            if eglGetCurrentSurface(0x3059) == s {
                eglMakeCurrent(self.display, null_mut(), null_mut(), self.context);
            }
            eglDestroySurface(self.display, s);
        }
    }
    pub unsafe fn terminate(&mut self) {
        if !self.display.is_null() {
            eglMakeCurrent(self.display, null_mut(), null_mut(), null_mut());
            if !self.context.is_null() {
                eglDestroyContext(self.display, self.context);
            }
            eglTerminate(self.display);
            *self = Self::default();
        }
    }
}
