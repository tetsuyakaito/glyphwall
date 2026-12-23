use super::{glDisable, Handle, GL_DITHER};
use std::{ffi::c_char, ptr::null_mut};
const EGL_NONE: i32 = 0x3038;
const EGL_OPENGL_API: u32 = 0x30a2;
const EGL_PLATFORM_SURFACELESS_MESA: u32 = 0x31dd;
#[link(name = "EGL")]
extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> Option<unsafe extern "C" fn()>;
    fn eglInitialize(d: Handle, major: *mut i32, minor: *mut i32) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglChooseConfig(
        d: Handle,
        attrs: *const i32,
        config: *mut Handle,
        count: i32,
        n: *mut i32,
    ) -> u32;
    fn eglCreateContext(d: Handle, config: Handle, share: Handle, attrs: *const i32) -> Handle;
    fn eglMakeCurrent(d: Handle, draw: Handle, read: Handle, ctx: Handle) -> u32;
    fn eglDestroyContext(d: Handle, context: Handle) -> u32;
    fn eglTerminate(d: Handle) -> u32;
    fn eglReleaseThread() -> u32;
}
/// Thread-affine context; drop dependent resources before this context.
/// One context per thread, to prevent safe calls targeting the wrong GL object namespace.
pub(super) struct Context {
    display: Handle,
    context: Handle,
}
impl Context {
    pub fn new() -> Result<Self, String> {
        let mut out = Self {
            display: null_mut(),
            context: null_mut(),
        };
        const START: &str = "Surfaceless EGL unavailable. Check libglvnd and the GPU driver.";
        const MAKING: &str = "Preview requires a GPU driver with surfaceless OpenGL 4.3.";
        unsafe {
            type GetDisplay = unsafe extern "C" fn(u32, Handle, *const i32) -> Handle;
            let proc = eglGetProcAddress(c"eglGetPlatformDisplayEXT".as_ptr()).ok_or(START)?;
            let get_display: GetDisplay =
                std::mem::transmute::<unsafe extern "C" fn(), GetDisplay>(proc);
            out.display = get_display(EGL_PLATFORM_SURFACELESS_MESA, null_mut(), std::ptr::null());
            if out.display.is_null()
                || eglInitialize(out.display, null_mut(), null_mut()) == 0
                || eglBindAPI(EGL_OPENGL_API) == 0
            {
                return Err(START.into());
            }
            let cfg = [0x3033, 1, 0x3040, 8, EGL_NONE];
            let mut config = null_mut();
            let mut n = 0;
            let attrs = [0x3098, 4, 0x30fb, 3, 0x30fd, 1, EGL_NONE];
            if eglChooseConfig(out.display, cfg.as_ptr(), &mut config, 1, &mut n) != 0 && n != 0 {
                out.context = eglCreateContext(out.display, config, null_mut(), attrs.as_ptr());
            }
            if out.context.is_null()
                || eglMakeCurrent(out.display, null_mut(), null_mut(), out.context) == 0
            {
                return Err(MAKING.into());
            }
            glDisable(GL_DITHER);
        }
        Ok(out)
    }
}
impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            if !self.context.is_null() {
                eglMakeCurrent(self.display, null_mut(), null_mut(), null_mut());
                eglDestroyContext(self.display, self.context);
            }
            if !self.display.is_null() {
                eglTerminate(self.display);
            }
            eglReleaseThread();
        }
    }
}
