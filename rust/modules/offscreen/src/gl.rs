//! OpenGL declarations shared by native Linux EGL and Windows WGL backends.
use std::{
    ffi::{c_char, c_void, CStr},
    marker::PhantomData,
    rc::Rc,
};
type Handle = *mut c_void;
type Bitfield = u32;
type Enum = u32;
type Id = u32;
type Int = i32;
type Size = i32;
type Bool = u8;
macro_rules! gl_api {
    ($(fn $name:ident($($arg:ident:$ty:ty),* $(,)?) $(->$ret:ty)?;)*) => {
        #[cfg(not(windows))]
        #[link(name = "GL")]
        extern "C" {
            $(pub(crate) fn $name($($arg:$ty),*) $(->$ret)?;)*
        }
        #[cfg(windows)]
        #[allow(non_snake_case)]
        struct GlFns { $($name: unsafe extern "system" fn($($ty),*) $(->$ret)?,)* }
        #[cfg(windows)]
        thread_local! {static GL:std::cell::Cell<Option<GlFns>>=const {std::cell::Cell::new(None)};}
        #[cfg(windows)]
        fn load_gl(resolve:impl Fn(&CStr)->*const c_void)->Result<(),String>{
            let loaded=GlFns {
                $($name:{
                    let c=unsafe{CStr::from_bytes_with_nul_unchecked(concat!(stringify!($name), "\0").as_bytes())};
                    let p=resolve(c);
                    if p.is_null(){return Err(format!("OpenGL driver is missing {}",c.to_string_lossy()));}
                    // The prototypes above are the corresponding OpenGL ABI entry points.
                    unsafe{std::mem::transmute::<*const c_void, unsafe extern "system" fn($($ty),*)$(->$ret)?>(p)}
                },)*
            };
            GL.with(|cell|cell.set(Some(loaded)));Ok(())
        }
        $(
            #[cfg(windows)]
            #[allow(non_snake_case)]
            pub(crate) unsafe fn $name($($arg:$ty),*) $(->$ret)?{
                GL.with(|cell|{
                    // Only call while the native context which populated the table is current.
                    let f=(*cell.as_ptr()).as_ref().expect("current WGL dispatch").$name;
                    f($($arg),*)
                })
            }
        )*
    }
}
gl_api! {
    fn glDisable(cap: Enum);
    fn glGetString(what: Enum) -> *const u8;
    fn glGetError() -> Enum;
    fn glCreateShader(kind: Enum) -> Id;
    fn glShaderSource(
        shader: Id,
        count: Size,
        sources: *const *const c_char,
        lengths: *const Int,
    );
    fn glCompileShader(shader: Id);
    fn glGetShaderiv(shader: Id, pname: Enum, param: *mut Int);
    fn glGetShaderInfoLog(shader: Id, max: Size, actual: *mut Size, log: *mut c_char);
    fn glDeleteShader(shader: Id);
    fn glCreateProgram() -> Id;
    fn glAttachShader(program: Id, shader: Id);
    fn glLinkProgram(program: Id);
    fn glGetProgramiv(program: Id, pname: Enum, param: *mut Int);
    fn glGetProgramInfoLog(program: Id, max: Size, actual: *mut Size, log: *mut c_char);
    fn glDeleteProgram(program: Id);
    fn glDetachShader(program: Id, shader: Id);
    fn glGetIntegerv(pname: Enum, data: *mut Int);
    fn glActiveTexture(texture: Enum);
    fn glBindTexture(target: Enum, texture: Id);
    fn glGenTextures(n: Size, textures: *mut Id);
    fn glDeleteTextures(n: Size, textures: *const Id);
    fn glTexStorage2D(target: Enum, levels: Size, internal: Enum, w: Size, h: Size);
    fn glTexParameteri(target: Enum, pname: Enum, param: Int);
    fn glTexSubImage2D(
        target: Enum,
        level: Int,
        x: Int,
        y: Int,
        w: Size,
        h: Size,
        format: Enum,
        kind: Enum,
        p: *const c_void,
    );
    fn glTexImage1D(
        target: Enum,
        level: Int,
        internal: Int,
        w: Size,
        border: Int,
        format: Enum,
        kind: Enum,
        p: *const c_void,
    );
    fn glTexSubImage1D(
        target: Enum,
        level: Int,
        x: Int,
        w: Size,
        format: Enum,
        kind: Enum,
        p: *const c_void,
    );
    fn glGenBuffers(n: Size, buffers: *mut Id);
    fn glDeleteBuffers(n: Size, buffers: *const Id);
    fn glBindBuffer(target: Enum, buffer: Id);
    fn glBufferData(target: Enum, size: isize, data: *const c_void, usage: Enum);
    fn glUseProgram(program: Id);
    fn glBindImageTexture(
        unit: Id,
        texture: Id,
        level: Int,
        layered: Bool,
        layer: Int,
        access: Enum,
        format: Enum,
    );
    fn glDispatchCompute(x: Id, y: Id, z: Id);
    fn glMemoryBarrier(bits: Bitfield);
    fn glGenerateMipmap(target: Enum);
    fn glGetUniformLocation(program: Id, name: *const c_char) -> Int;
    fn glUniform1f(location: Int, value: f32);
    fn glUniform1i(location: Int, value: Int);
    fn glUniform1ui(location: Int, value: Id);
    fn glUniform2f(location: Int, x: f32, y: f32);
    fn glUniform4f(location: Int, x: f32, y: f32, z: f32, w: f32);
    fn glBindBufferBase(target: Enum, index: Id, buffer: Id);
    fn glGenVertexArrays(n: Size, arrays: *mut Id);
    fn glDeleteVertexArrays(n: Size, arrays: *const Id);
    fn glBindVertexArray(vao: Id);
    fn glDrawArrays(mode: Enum, first: Int, count: Size);
    fn glViewport(x: Int, y: Int, w: Size, h: Size);
    fn glGenFramebuffers(n: Size, buffers: *mut Id);
    fn glDeleteFramebuffers(n: Size, buffers: *const Id);
    fn glBindFramebuffer(target: Enum, fbo: Id);
    fn glDrawBuffer(buffer: Enum);
    fn glReadBuffer(buffer: Enum);
    fn glBlitFramebuffer(
        sx0: Int,sy0: Int,sx1: Int,sy1: Int,dx0: Int,dy0: Int,dx1: Int,dy1: Int,
        mask: Bitfield,filter: Enum,
    );
    fn glFramebufferTexture2D(
        target: Enum,
        attachment: Enum,
        textarget: Enum,
        texture: Id,
        level: Int,
    );
    fn glCheckFramebufferStatus(target: Enum) -> Enum;
    fn glPixelStorei(pname: Enum, param: Int);
    fn glReadPixels(
        x: Int,
        y: Int,
        w: Size,
        h: Size,
        format: Enum,
        kind: Enum,
        data: *mut c_void,
    );
    fn glGetTexImage(
        target: Enum,
        level: Int,
        format: Enum,
        kind: Enum,
        data: *mut c_void,
    );
    fn glFinish();
}
pub(crate) const GL_DITHER: Enum = 0x0bd0;
pub(crate) fn check(op: &str) -> Result<(), String> {
    let e = unsafe { glGetError() };
    if e == 0 {
        Ok(())
    } else {
        Err(format!("{op} GL error {e}"))
    }
}

#[cfg(not(windows))]
mod egl;
#[cfg(windows)]
mod wgl;
#[cfg(not(windows))]
use egl::Context;
#[cfg(windows)]
use wgl::Context;

thread_local! { static ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// Thread-affine native context. Dropping it unbinds the platform context and
/// frees its drawable. Borrow this from renderer objects to enforce drop order.
pub struct Offscreen {
    _native: Option<Context>,
    _thread: PhantomData<Rc<()>>,
}
impl Offscreen {
    pub fn new() -> Result<Self, String> {
        if ACTIVE.with(|x| x.replace(true)) {
            return Err("An offscreen context is already active on this thread".into());
        }
        match Context::new() {
            Ok(native) => Ok(Self {
                _native: Some(native),
                _thread: PhantomData,
            }),
            Err(err) => {
                ACTIVE.with(|x| x.set(false));
                Err(err)
            }
        }
    }
    /// Render token which does not own, activate or destroy the display context.
    ///
    /// # Safety
    /// A compatible Linux desktop OpenGL core context must be current on this
    /// thread. Callers keep that exact context alive/current when making GL
    /// calls or dropping any resources built from this token.
    #[cfg(target_os = "linux")]
    pub unsafe fn borrow_current() -> Result<Self, String> {
        if ACTIVE.with(|x| x.get()) {
            return Err("An OpenGL render token is already active on this thread".into());
        }
        if glGetString(0x1f02).is_null() {
            return Err("No current Linux OpenGL context".into());
        }
        let (mut major,mut minor,mut profile)=(0,0,0);
        glGetIntegerv(0x821b,&mut major);
        glGetIntegerv(0x821c,&mut minor);
        glGetIntegerv(0x9126,&mut profile);
        if (major,minor)<(4,3)||profile&1==0 {
            return Err("OpenGL 4.3 core context required".into());
        }
        ACTIVE.with(|x| x.set(true));
        Ok(Self { _native:None, _thread:PhantomData })
    }
    pub fn version(&self) -> String {
        unsafe { gl_string(0x1f02) }
    }
    pub fn renderer(&self) -> String {
        unsafe { gl_string(0x1f01) }
    }
}
/// Drop-checked borrow for public types with non-owning GL ID fields.
///
/// A reference field alone can stop being live before enclosing implicit
/// drop glue runs if its neighboring ID fields do not carry the lifetime.
/// An explicit destructor makes Rust's drop check keep the context borrowed
/// until after those GL resources are released.
pub(crate) struct ContextLease<'g> {
    context: &'g Offscreen,
}
impl<'g> ContextLease<'g> {
    pub(crate) fn new(context: &'g Offscreen) -> Self {
        Self { context }
    }
    pub(crate) fn get(&self) -> &'g Offscreen {
        self.context
    }
}
impl Drop for ContextLease<'_> {
    fn drop(&mut self) {}
}
impl Drop for Offscreen {
    fn drop(&mut self) {
        ACTIVE.with(|x| x.set(false));
    }
}
unsafe fn gl_string(tag: Enum) -> String {
    let p = glGetString(tag);
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p.cast()).to_string_lossy().into_owned()
    }
}
