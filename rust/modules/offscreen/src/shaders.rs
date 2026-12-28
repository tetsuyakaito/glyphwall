use crate::gl::*;
use std::{ffi::CStr, fs, path::Path};
const GL_COMPUTE_SHADER: u32 = 0x91b9;
const GL_VERTEX_SHADER: u32 = 0x8b31;
const GL_FRAGMENT_SHADER: u32 = 0x8b30;
const GL_COMPILE_STATUS: u32 = 0x8b81;
const GL_LINK_STATUS: u32 = 0x8b82;
struct Shader(u32);
impl Drop for Shader {
    fn drop(&mut self) {
        unsafe { glDeleteShader(self.0) }
    }
}
struct ProgramId(u32);
impl Drop for ProgramId {
    fn drop(&mut self) {
        unsafe { glDeleteProgram(self.0) }
    }
}
pub(crate) struct Program<'a> {
    id: ProgramId,
    _ctx: &'a Offscreen,
}
fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|_| format!("Cannot read shader {}", path.display()))
}
impl Shader {
    fn compile(kind: u32, src: &[u8], path: &Path) -> Result<Self, String> {
        let len = i32::try_from(src.len()).map_err(|_| "Shader is too large")?;
        unsafe {
            let shader = Self(glCreateShader(kind));
            if shader.0 == 0 {
                return Err(format!("Cannot create shader {}", path.display()));
            }
            glShaderSource(shader.0, 1, &src.as_ptr().cast(), &len);
            glCompileShader(shader.0);
            let mut ok = 0;
            glGetShaderiv(shader.0, GL_COMPILE_STATUS, &mut ok);
            if ok == 0 {
                let mut log = vec![0u8; 4096];
                let mut n = 0;
                glGetShaderInfoLog(shader.0, log.len() as i32, &mut n, log.as_mut_ptr().cast());
                return Err(format!(
                    "{}: {}",
                    path.display(),
                    String::from_utf8_lossy(&log[..n.max(0) as usize])
                ));
            }
            Ok(shader)
        }
    }
}
impl<'a> Program<'a> {
    fn link(ctx: &'a Offscreen, shaders: &[Shader], name: &Path) -> Result<Self, String> {
        unsafe {
            let out = Self {
                id: ProgramId(glCreateProgram()),
                _ctx: ctx,
            };
            if out.id.0 == 0 {
                return Err(format!("Cannot create program {}", name.display()));
            }
            for s in shaders {
                glAttachShader(out.id.0, s.0)
            }
            glLinkProgram(out.id.0);
            for s in shaders {
                glDetachShader(out.id.0, s.0)
            }
            let mut ok = 0;
            glGetProgramiv(out.id.0, GL_LINK_STATUS, &mut ok);
            if ok == 0 {
                let mut log = vec![0u8; 4096];
                let mut n = 0;
                glGetProgramInfoLog(out.id.0, log.len() as i32, &mut n, log.as_mut_ptr().cast());
                return Err(format!(
                    "{}: {}",
                    name.display(),
                    String::from_utf8_lossy(&log[..n.max(0) as usize])
                ));
            }
            Ok(out)
        }
    }
    pub(crate) fn surface_cut(ctx: &'a Offscreen) -> Result<Self,String> {
        let path=Path::new("surface-cut.comp");
        let shader=Shader::compile(GL_COMPUTE_SHADER,include_bytes!("surface-cut.comp"),path)?;
        Self::link(ctx,&[shader],path)
    }
    fn compute(ctx: &'a Offscreen, path: &Path) -> Result<Self, String> {
        Self::link(
            ctx,
            &[Shader::compile(GL_COMPUTE_SHADER, &read(path)?, path)?],
            path,
        )
    }
    fn motion(ctx: &'a Offscreen, dir: &Path, name: &str) -> Result<Self, String> {
        let vert = dir.join("screen.vert");
        let frag = dir.join(name);
        let mut text = read(&dir.join("raster.glsl"))?;
        text.push(b'\n');
        text.extend(read(&frag)?);
        let fs = Shader::compile(GL_FRAGMENT_SHADER, &text, &frag)?;
        let vs = Shader::compile(GL_VERTEX_SHADER, &read(&vert)?, &vert)?;
        Self::link(ctx, &[vs, fs], &frag)
    }
    pub(crate) fn id(&self) -> u32 {
        self.id.0
    }
    pub(crate) fn loc(&self, name: &CStr) -> i32 {
        unsafe { glGetUniformLocation(self.id.0, name.as_ptr()) }
    }
}
/// Shader objects owned by the caller's OpenGL context.
///
/// ```compile_fail,E0505
/// use glyphfall_offscreen::{gl::Offscreen, shaders::Programs};
/// use std::path::Path;
///
/// fn drop_context_first(root: &Path) {
///     let context = Offscreen::new().unwrap();
///     let _shaders = Programs::new(&context, root).unwrap();
///     drop(context);
/// }
/// ```
pub struct Programs<'a> {
    pub(crate) premul: Program<'a>,
    pub(crate) analyze: Program<'a>,
    pub(crate) still: Program<'a>,
    pub(crate) fall: Program<'a>,
    pub(crate) wipe: Program<'a>,
    pub(crate) refine: Program<'a>,
    _context: ContextLease<'a>,
}
impl<'a> Programs<'a> {
    pub fn new(ctx: &'a Offscreen, root: &Path) -> Result<Self, String> {
        let shaders = root.join("shaders");
        let ascii = shaders.join("ascii");
        let motion = shaders.join("motion");
        let programs = Self {
            premul: Program::compute(ctx, &ascii.join("premultiply.comp"))?,
            analyze: Program::compute(ctx, &ascii.join("analyze.comp"))?,
            still: Program::motion(ctx, &motion, "still.frag")?,
            fall: Program::motion(ctx, &motion, "fall.frag")?,
            wipe: Program::motion(ctx, &motion, "wipe.frag")?,
            refine: Program::motion(ctx, &motion, "refine.frag")?,
            _context: ContextLease::new(ctx),
        };
        check("compile original shaders")?;
        Ok(programs)
    }
    pub fn all_linked(&self) -> bool {
        [
            &self.premul,
            &self.analyze,
            &self.still,
            &self.fall,
            &self.wipe,
            &self.refine,
        ]
        .into_iter()
        .all(|p| p.id() != 0)
    }
}
