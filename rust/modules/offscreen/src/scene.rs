//! GNU GPL v3 or later; Rust port of pinned Glyphfall renderer, motion draws, and Scene.
use crate::{gl::*, shaders::Programs};
use glyphfall_atlas::{
    make_atlas_bands,
    plan::{analyze_plan, scene_cut, Frame as View},
    Typeface,
};
use glyphwall_motion_recovery::{columns_into, stage, Settings as MotionSettings};
pub use glyphwall_motion_recovery::{Effect, Stage};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    mem,
    path::{Path, PathBuf},
    ptr,
    rc::{Rc, Weak},
};
const TEX_1: u32 = 0xde0;
const TEX_2: u32 = 0xde1;
const TEX0: u32 = 0x84c0;
const LINEAR: u32 = 0x2601;
const NEAREST: u32 = 0x2600;
const MIN: u32 = 0x2801;
const MAG: u32 = 0x2800;
const WRAP_S: u32 = 0x2802;
const WRAP_T: u32 = 0x2803;
const CLAMP: u32 = 0x812f;
const RGBA: u32 = 0x1908;
const BGRA: u32 = 0x80e1;
const RED: u32 = 0x1903;
const BYTE: u32 = 0x1401;
const FLOAT: u32 = 0x1406;
const R8: u32 = 0x8229;
const RGBA8: u32 = 0x8058;
const RGBA32F: u32 = 0x8814;
const READ_WRITE: u32 = 0x88ba;
const UBO: u32 = 0x8a11;
const FRAMEBUFFER: u32 = 0x8d40;
const ATTACHMENT: u32 = 0x8ce0;
const TEX_UPDATE: u32 = 0x100;
const TEX_FETCH: u32 = 8;
const IMAGE_ACCESS: u32 = 0x20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}
type SurfaceUpload = dyn Fn(u32) -> Result<(), String>;
enum RgbaStorage {
    External(Box<SurfaceUpload>),
    Owned(Vec<u8>),
    Shared(Box<dyn AsRef<[u8]>>),
}
pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub sar: f64,
    rgba: RgbaStorage,
}
impl Frame {
    /// Move an owned RGBA buffer into a render picture.
    pub fn from_owned(w: i32, h: i32, sar: f64, rgba: Vec<u8>) -> Self {
        Self { w, h, sar, rgba: RgbaStorage::Owned(rgba) }
    }
    /// Keep a shared RGBA source alive without copying its pixel buffer.
    /// The source must return the same immutable bytes for its entire lifetime.
    pub fn from_shared(
        w: i32, h: i32, sar: f64, rgba: impl AsRef<[u8]> + 'static,
    ) -> Self {
        Self { w, h, sar, rgba: RgbaStorage::Shared(Box::new(rgba)) }
    }
    /// Opaque external sources populate level zero of the current GL texture.
    pub fn from_surface(w:i32, h:i32, sar:f64, upload:impl Fn(u32)->Result<(),String>+'static)->Self {
        Self {w,h,sar,rgba:RgbaStorage::External(Box::new(upload))}
    }
    /// CPU pixel storage, empty for an opaque external texture.
    pub fn rgba(&self) -> &[u8] {
        match &self.rgba {
            RgbaStorage::External(..) => &[],
            RgbaStorage::Owned(bytes) => bytes,
            RgbaStorage::Shared(source) => source.as_ref().as_ref(),
        }
    }
    fn view(&self) -> View<'_> {
        View {
            w: self.w,
            h: self.h,
            sar: self.sar,
            rgba: self.rgba(),
        }
    }
}
pub type Picture = Rc<Frame>;
#[derive(Clone)]
pub struct Settings {
    pub effect: Effect,
    pub duration_ms: i32,
    pub start_cols: i32,
    pub cols: i32,
    pub max_cols: i32,
    pub rtl: bool,
    pub mono: bool,
    pub contain: bool,
    pub spaces: bool,
    pub seed: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            effect: Effect::Fall,
            duration_ms: 5000,
            start_cols: 80,
            cols: 0,
            max_cols: 200,
            rtl: false,
            mono: false,
            contain: false,
            spaces: false,
            seed: 42,
        }
    }
}
impl Settings {
    fn needs_outgoing_frame(&self) -> bool {
        self.effect != Effect::None && self.duration_ms > 0
    }
    fn motion(&self) -> MotionSettings {
        MotionSettings {
            effect: self.effect,
            duration_ms: self.duration_ms,
            start_cols: self.start_cols,
            cols: self.cols,
            max_cols: self.max_cols,
        }
    }
    fn options(&self) -> [bool; 3] {
        [self.mono, self.contain, self.spaces]
    }
    fn auto_cols(&self, size: Size) -> i32 {
        self.max_cols.min(80.max((size.w + 3) / 6))
    }
    fn valid(&self) -> bool {
        self.max_cols > 0 && self.max_cols <= 16384 && self.cols >= 0 && self.cols <= 16384
    }
}
struct Texture(u32);
impl Texture {
    fn new() -> Self {
        let mut id = 0;
        unsafe { glGenTextures(1, &mut id) };
        Self(id)
    }
    fn alloc(w: i32, h: i32, internal: u32, filter: u32, levels: i32) -> Result<Self, String> {
        let out = Self::new();
        unsafe {
            glBindTexture(TEX_2, out.0);
            glTexStorage2D(TEX_2, levels, internal, w, h);
            if glGetError() != 0 {
                return Err(format!("Cannot allocate GPU texture {w}x{h}"));
            }
            glTexParameteri(TEX_2, MIN, if levels > 1 { 0x2703 } else { filter as i32 });
            glTexParameteri(TEX_2, MAG, filter as i32);
            glTexParameteri(TEX_2, WRAP_S, CLAMP as i32);
            glTexParameteri(TEX_2, WRAP_T, CLAMP as i32);
        }
        Ok(out)
    }
}
impl Drop for Texture {
    fn drop(&mut self) {
        unsafe { glDeleteTextures(1, &self.0) }
    }
}
struct Buffer(u32);
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { glDeleteBuffers(1, &self.0) }
    }
}
struct Vao(u32);
impl Drop for Vao {
    fn drop(&mut self) {
        unsafe { glDeleteVertexArrays(1, &self.0) }
    }
}
struct Fbo(u32);
impl Drop for Fbo {
    fn drop(&mut self) {
        unsafe { glDeleteFramebuffers(1, &self.0) }
    }
}
struct Strike {
    atlas: Texture,
    buf: Buffer,
}
impl Strike {
    fn new(font: &Path, cw: i32) -> Result<Self, String> {
        let mut atlas = None;
        let glyphs = make_atlas_bands(font, cw, |y, w, h, bytes| {
            if atlas.is_none() {
                atlas = Some(Texture::alloc(w as i32, (6 * h) as i32, R8, LINEAR, 1)?);
            }
            // Rasterization does not touch GL; the texture stays bound between bands.
            unsafe {
                glTexSubImage2D(TEX_2, 0, 0, y as i32, w as i32, h as i32,
                                RED, BYTE, bytes.as_ptr().cast());
            }
            Ok(())
        })?;
        let atlas = atlas.ok_or("No font atlas bands")?;
        let table = Typeface::from_glyphs(&glyphs);
        let mut buf = Buffer(0);
        unsafe {
            glGenBuffers(1, &mut buf.0);
            glBindBuffer(UBO, buf.0);
            glBufferData(
                UBO,
                mem::size_of::<Typeface>() as isize,
                (&table as *const Typeface).cast(),
                0x88e4,
            );
            glBindBuffer(UBO, 0);
        }
        check("font strike upload")?;
        Ok(Self { atlas, buf })
    }
}
struct Shared<'g> {
    font: PathBuf,
    programs: Programs<'g>,
    cut_program: Option<crate::shaders::Program<'g>>,
    context: &'g Offscreen,
    strikes: BTreeMap<i32, Strike>,
    source: Option<(Texture, Size)>,
    uploaded: Weak<Frame>,
    limit: i32,
}
impl<'g> Shared<'g> {
    fn new(ctx: &'g Offscreen, root: &Path) -> Result<Self, String> {
        let programs = Programs::new(ctx, root)?;
        let mut limit = 0;
        unsafe { glGetIntegerv(0x0d33, &mut limit) }
        Ok(Self {
            font: root.join("fonts/mono.ttf"),
            programs,
            context: ctx,
            cut_program: None,
            strikes: BTreeMap::new(),
            source: None,
            uploaded: Weak::new(),
            limit,
        })
    }
    fn prepare(&mut self, frame: &Picture) -> Result<(), String> {
        let size = Size {
            w: frame.w,
            h: frame.h,
        };
        unsafe { glActiveTexture(TEX0) }
        if self
            .uploaded
            .upgrade()
            .is_some_and(|p| Rc::ptr_eq(&p, frame))
        {
            unsafe { glBindTexture(TEX_2, self.source.as_ref().expect("uploaded source").0 .0) }
            return Ok(());
        }
        if size.w > self.limit || size.h > self.limit {
            return Err(format!("Source exceeds GL_MAX_TEXTURE_SIZE {}", self.limit));
        }
        self.uploaded = Weak::new();
        if self.source.as_ref().is_none_or(|(_, s)| *s != size) {
            self.source = None;
            let levels = 32 - (size.w.max(size.h) as u32).leading_zeros();
            self.source = Some((
                Texture::alloc(size.w, size.h, RGBA8, LINEAR, levels as i32)?,
                size,
            ));
        }
        let src = self.source.as_ref().unwrap().0 .0;
        unsafe {
            glBindTexture(TEX_2, src);
        }
        if let RgbaStorage::External(upload) = &frame.rgba {
            upload(src)?;
        } else {
            unsafe {
                glTexSubImage2D(TEX_2, 0, 0, 0, size.w, size.h, RGBA, BYTE,
                    frame.rgba().as_ptr().cast());
            }
        }
        unsafe {
            glBindTexture(TEX_2, src);
            glUseProgram(self.programs.premul.id());
            glBindImageTexture(0, src, 0, 0, 0, READ_WRITE, RGBA8);
            glDispatchCompute(
                (size.w as u32).div_ceil(16),
                (size.h as u32).div_ceil(16),
                1,
            );
            glMemoryBarrier(TEX_UPDATE | TEX_FETCH);
            glGenerateMipmap(TEX_2);
            glBindImageTexture(0, 0, 0, 0, 0, READ_WRITE, RGBA8);
            glUseProgram(0);
        }
        if unsafe { glGetError() } != 0 {
            return Err("Cannot upload source to OpenGL".into());
        }
        self.uploaded = Rc::downgrade(frame);
        Ok(())
    }
}
#[derive(Clone, Copy)]
struct Grid {
    cells: u32,
    atlas: u32,
    snapshot: u32,
    cols: i32,
    rows: i32,
    cw: i32,
    pad: i32,
    size: Size,
}
impl Grid {
    fn empty() -> Self {
        Self {
            cells: 0,
            atlas: 0,
            snapshot: 0,
            cols: 0,
            rows: 0,
            cw: 0,
            pad: 0,
            size: Size { w: 1920, h: 1080 },
        }
    }
}
struct Level {
    _store: Texture,
    grid: Grid,
    options: [bool; 3],
    cached: bool,
    history: bool,
}
#[derive(Default)]
struct Renderer {
    samples: Option<Buffer>,
    picture: Option<Picture>,
    levels: BTreeMap<i32, Level>,
}
impl Renderer {
    // The SSBO belongs to this renderer, independent of the shared upload
    // texture and of any retiring scene or uncommitted selection.
    fn surface_history(&mut self, gpu: &mut Shared<'_>, initialized: bool) -> Result<(), String> {
        const STORAGE: u32 = 0x90d2;
        const STORAGE_BARRIER: u32 = 0x2000;
        if gpu.cut_program.is_none() {
            gpu.cut_program = Some(crate::shaders::Program::surface_cut(gpu.context)?);
        }
        let program = gpu.cut_program.as_ref().unwrap();
        if self.samples.is_none() {
            let mut buf = Buffer(0);
            unsafe {
                glGenBuffers(1, &mut buf.0);
                glBindBuffer(STORAGE, buf.0);
                glBufferData(STORAGE, (1 + 32 * 18) * 4, ptr::null(), 0x88e8);
                glBindBuffer(STORAGE, 0);
            }
            check("allocate GPU scene history")?;
            self.samples = Some(buf);
        }
        unsafe {
            glUseProgram(program.id());
            glBindBufferBase(STORAGE, 0, self.samples.as_ref().unwrap().0);
            glUniform1i(program.loc(c"initialized"), initialized as i32);
            glUniform1i(program.loc(c"resetGrid"), 0);
            glMemoryBarrier(STORAGE_BARRIER | TEX_FETCH | IMAGE_ACCESS);
            glDispatchCompute(1, 1, 1);
            glMemoryBarrier(STORAGE_BARRIER);
            if initialized {
                glUniform1i(program.loc(c"resetGrid"), 1);
                for level in self.levels.values().filter(|l| l.cached) {
                    glBindImageTexture(0, level.grid.cells, 0, 0, 0, READ_WRITE, RGBA32F);
                    glDispatchCompute(1, 1, 1);
                }
                glMemoryBarrier(IMAGE_ACCESS | TEX_FETCH | STORAGE_BARRIER);
                glBindImageTexture(0, 0, 0, 0, 0, READ_WRITE, RGBA32F);
            }
            glBindBufferBase(STORAGE, 0, 0);
            glUseProgram(0);
        }
        check("GPU scene history")
    }

    fn upload(&mut self, frame: Picture, gpu: &mut Shared<'_>) -> Result<(), String> {
        if matches!(frame.rgba,RgbaStorage::External(..)) {
            if frame.w<=0 || frame.h<=0 || !frame.sar.is_finite() || frame.sar<=0. {
                return Err("Invalid external source dimensions".into());
            }
        } else {
            frame.view().validate()?;
        }
        if self.picture.as_ref().is_some_and(|p| Rc::ptr_eq(p, &frame)) {
            return Ok(());
        }
        gpu.prepare(&frame)?;
        let cut = match &self.picture {
            Some(p) if p.w==frame.w && p.h==frame.h && p.sar==frame.sar => {
                match (&p.rgba,&frame.rgba) {
                    (RgbaStorage::External(_),RgbaStorage::External(_)) => false,
                    (RgbaStorage::External(_),_) | (_,RgbaStorage::External(_)) => true,
                    _ => scene_cut(p.view(), frame.view())?,
                }
            }
            _ => true,
        };
        if matches!(frame.rgba,RgbaStorage::External(_)) {
            self.surface_history(gpu,!cut)?;
        }
        for l in self.levels.values_mut() {
            l.history = l.cached && !cut;
            l.cached = false;
        }
        self.picture = Some(frame);
        Ok(())
    }
    fn analyze(
        &mut self,
        gpu: &mut Shared<'_>,
        size: Size,
        cols: i32,
        s: &Settings,
    ) -> Result<Grid, String> {
        let f = self
            .picture
            .as_ref()
            .ok_or("Renderer requires a source frame")?;
        let p = analyze_plan(
            [size.w, size.h],
            cols,
            [f.w, f.h],
            f.sar,
            s.contain,
            gpu.limit,
        )?;
        let resize = self.levels.get(&cols).is_none_or(|l| l.grid.size != size);
        let options = s.options();
        if let Some(l) = self.levels.get(&cols) {
            if !resize && l.cached && l.options == options {
                return Ok(l.grid);
            }
        }
        unsafe { glActiveTexture(TEX0) }
        if let std::collections::btree_map::Entry::Vacant(v) = gpu.strikes.entry(p.cw) {
            v.insert(Strike::new(&gpu.font, p.cw)?);
        }
        let strike = &gpu.strikes[&p.cw];
        if resize {
            let cells = Texture::alloc(p.cols, p.rows, RGBA32F, NEAREST, 1)?;
            let grid = Grid {
                cells: cells.0,
                atlas: strike.atlas.0,
                snapshot: 0,
                cols: p.cols,
                rows: p.rows,
                cw: p.cw,
                pad: p.pad,
                size,
            };
            self.levels.insert(
                cols,
                Level {
                    _store: cells,
                    grid,
                    options,
                    cached: false,
                    history: false,
                },
            );
        }
        let buf = strike.buf.0;
        let level = self.levels.get_mut(&cols).unwrap();
        let history = !resize && level.options == options && level.history;
        gpu.prepare(f)?;
        let program = &gpu.programs.analyze;
        unsafe {
            glUseProgram(program.id());
            glUniform2f(program.loc(c"cell"), p.cell[0], p.cell[1]);
            glUniform2f(program.loc(c"scaleUV"), p.scale_uv[0], p.scale_uv[1]);
            glUniform1f(program.loc(c"lod"), p.lod);
            glUniform1i(program.loc(c"history"), history as i32);
            glUniform1i(program.loc(c"mono"), s.mono as i32);
            glUniform1i(program.loc(c"spaces"), s.spaces as i32);
            glBindBufferBase(UBO, 0, buf);
            glBindImageTexture(0, level.grid.cells, 0, 0, 0, READ_WRITE, RGBA32F);
            glMemoryBarrier(IMAGE_ACCESS);
            glDispatchCompute(p.dispatch[0], p.dispatch[1], 1);
            glMemoryBarrier(TEX_FETCH | IMAGE_ACCESS);
            glBindImageTexture(0, 0, 0, 0, 0, READ_WRITE, RGBA32F);
            glBindBufferBase(UBO, 0, 0);
            glUseProgram(0);
        }
        level.history = true;
        level.cached = true;
        level.options = options;
        Ok(level.grid)
    }
}
fn bind_grid(index: u32, g: Grid) {
    unsafe {
        glActiveTexture(TEX0 + 2 * index);
        glBindTexture(TEX_2, if g.snapshot != 0 { g.snapshot } else { g.cells });
        glActiveTexture(TEX0 + 1 + 2 * index);
        glBindTexture(TEX_2, if g.snapshot != 0 { 0 } else { g.atlas });
        glUniform4f(
            1 + index as i32,
            if g.cells != 0 { g.cols as f32 } else { 0. },
            g.cw as f32,
            g.pad as f32,
            (g.snapshot != 0) as u32 as f32,
        );
    }
}
fn gcd(mut a: i32, mut b: i32) -> i32 {
    while b != 0 {
        (a, b) = (b, a % b)
    }
    a
}
struct Motion {
    vao: Vao,
    field: Texture,
    allocated: i32,
    strands: Vec<[f32; 4]>,
    compare: bool,
}
impl Motion {
    fn new() -> Self {
        let mut vao = Vao(0);
        unsafe { glGenVertexArrays(1, &mut vao.0) };
        Self {
            vao,
            field: Texture::new(),
            allocated: 0,
            strands: Vec::new(),
            compare: std::env::var_os("GLYPHFALL_REFINE_BLEND").as_deref()
                == Some(std::ffi::OsStr::new("1")),
        }
    }
    fn partition(&mut self, count: i32, seed: u32, t: f64) {
        columns_into(&mut self.strands, count as usize, seed, t);
        unsafe {
            glActiveTexture(TEX0 + 4);
            glBindTexture(TEX_1, self.field.0);
            if self.allocated != count {
                glTexParameteri(TEX_1, MIN, NEAREST as i32);
                glTexParameteri(TEX_1, MAG, NEAREST as i32);
                glTexImage1D(TEX_1, 0, RGBA32F as i32, count, 0, RGBA, FLOAT, ptr::null());
                self.allocated = count;
            }
            glTexSubImage1D(TEX_1, 0, 0, count, RGBA, FLOAT, self.strands.as_ptr().cast());
        }
    }
    fn draw(
        &mut self,
        programs: &Programs<'_>,
        old: Grid,
        a: Grid,
        b: Grid,
        st: &Stage,
        s: &Settings,
    ) {
        let size = a.size;
        let changing = s.duration_ms > 0 && s.effect != Effect::None;
        let reveal = changing && st.t > 0. && st.t < 1.25;
        let detail = changing
            && st.t > 1.55
            && st.t < 2.70
            && a.cols != b.cols
            && b.cells != 0
            && st.mix > 0.;
        unsafe {
            glViewport(0, 0, size.w, size.h);
            for flag in [0x0be2, 0x0b71, 0x0c11, GL_DITHER, 0x8db9] {
                glDisable(flag)
            }
            glBindVertexArray(self.vao.0);
            if reveal {
                let lateral = s.effect == Effect::Wipe;
                glUseProgram(if lateral {
                    programs.wipe.id()
                } else {
                    programs.fall.id()
                });
                bind_grid(0, old);
                bind_grid(1, a);
                glUniform1ui(3, s.seed);
                glUniform1f(4, st.t as f32);
                if lateral {
                    glUniform1i(5, s.rtl as i32)
                } else {
                    self.partition(
                        if old.cols > 0 {
                            old.cols
                        } else {
                            s.auto_cols(size)
                        },
                        s.seed,
                        st.t,
                    )
                }
            } else if detail {
                glUseProgram(programs.refine.id());
                bind_grid(0, a);
                bind_grid(1, b);
                glUniform1ui(3, s.seed);
                glUniform1i(5, s.rtl as i32);
                glUniform1f(6, st.mix);
                let common = gcd(a.cols, b.cols);
                let tiles = if common * 4 >= a.cols {
                    common as f32
                } else {
                    b.cols as f32 / 4.
                };
                glUniform1f(7, if self.compare { 0. } else { tiles });
                glUniform1i(8, (s.effect == Effect::Wipe) as i32);
            } else {
                glUseProgram(programs.still.id());
                bind_grid(0, if changing && st.t <= 0. { old } else { a });
            }
            glUniform2f(0, size.w as f32, size.h as f32);
            glDrawArrays(4, 0, 3);
            glBindVertexArray(0);
            glUseProgram(0);
            glActiveTexture(TEX0);
        }
    }
}
struct Target {
    size: Size,
    tex: Texture,
    fbo: Fbo,
}
impl Target {
    fn new(size: Size) -> Result<Self, String> {
        let tex = Texture::alloc(size.w, size.h, RGBA8, NEAREST, 1)?;
        let mut fbo = Fbo(0);
        unsafe {
            glGenFramebuffers(1, &mut fbo.0);
            glBindFramebuffer(FRAMEBUFFER, fbo.0);
            glViewport(0, 0, size.w, size.h);
            glFramebufferTexture2D(FRAMEBUFFER, ATTACHMENT, TEX_2, tex.0, 0);
            if glCheckFramebufferStatus(FRAMEBUFFER) != 0x8cd5 {
                return Err("Cannot allocate presentation framebuffer".into());
            }
        }
        Ok(Self { size, tex, fbo })
    }
    fn bind(&self) {
        unsafe {
            glBindFramebuffer(FRAMEBUFFER, self.fbo.0);
            glViewport(0, 0, self.size.w, self.size.h)
        }
    }
    fn read_bgra_into(&self, bytes: &mut [u8]) -> Result<(), String> {
        let expected = (self.size.w as usize)
            .checked_mul(self.size.h as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or("Invalid desktop BGRA dimensions")?;
        if bytes.len() != expected {
            return Err("Invalid desktop BGRA byte length".into());
        }
        self.bind();
        unsafe {
            glReadBuffer(ATTACHMENT);
            glReadPixels(
                0,
                0,
                self.size.w,
                self.size.h,
                BGRA,
                BYTE,
                bytes.as_mut_ptr().cast(),
            );
            glBindFramebuffer(FRAMEBUFFER, 0);
        }
        check("desktop readback")
    }
    fn read(&self, top_down: bool) -> Result<Vec<u8>, String> {
        self.bind();
        let stride = self.size.w as usize * 4;
        let mut bytes = vec![0u8; stride * self.size.h as usize];
        unsafe {
            glPixelStorei(0x0d05, 1);
            glReadPixels(
                0,
                0,
                self.size.w,
                self.size.h,
                RGBA,
                BYTE,
                bytes.as_mut_ptr().cast(),
            );
        }
        check("read pixels")?;
        if top_down {
            for y in 0..self.size.h as usize / 2 {
                let p = y * stride;
                let q = (self.size.h as usize - 1 - y) * stride;
                let (left, right) = bytes.split_at_mut(q);
                left[p..p + stride].swap_with_slice(&mut right[..stride]);
            }
        }
        Ok(bytes)
    }
}
/// Source renderer and spare snapshot target prepared without replacing the
/// active scene. Commit to the same scene before any intervening scene update.
/// It may outlive its scene, but never the owning render-context token.
///
/// Returning a ticket allocated by a local context is rejected:
/// ```compile_fail,E0515
/// use glyphfall_offscreen::{gl::Offscreen, scene::{Picture, Prepared, Scene, Settings, Size}};
/// use std::path::Path;
///
/// fn escape<'g>(root: &Path, frame: Picture) -> Prepared<'g> {
///     let context = Offscreen::new().unwrap();
///     let mut scene = Scene::new(&context, root, Size { w: 64, h: 64 }).unwrap();
///     scene.prepare(frame, Settings::default()).unwrap()
/// }
/// ```
///
/// Even an unread ticket still needs a live context when it drops:
/// ```compile_fail,E0505
/// use glyphfall_offscreen::{gl::Offscreen, scene::{Picture, Scene, Settings, Size}};
/// use std::path::Path;
///
/// fn drop_context_first(root: &Path, frame: Picture) {
///     let context = Offscreen::new().unwrap();
///     let _ticket = {
///         let mut scene = Scene::new(&context, root, Size { w: 64, h: 64 }).unwrap();
///         scene.prepare(frame, Settings::default()).unwrap()
///     };
///     drop(context);
/// } // Rust would still have to drop _ticket's GL textures here.
/// ```
pub struct Prepared<'g> {
    scene: Weak<()>,
    revision: u64,
    settings: Settings,
    renderer: Renderer,
    spare: Option<Target>,
    // Declared last so the GL resources' destructors run before the lease.
    _context: ContextLease<'g>,
}
/// Stateful capture scene: keeps stills and transition history on the OpenGL device.
///
/// A scene protects the context even if its only remaining use is implicit drop:
/// ```compile_fail,E0505
/// use glyphfall_offscreen::{gl::Offscreen, scene::{Scene, Size}};
/// use std::path::Path;
///
/// fn drop_context_first(root: &Path) {
///     let context = Offscreen::new().unwrap();
///     let _scene = Scene::new(&context, root, Size { w: 64, h: 64 }).unwrap();
///     drop(context);
/// }
/// ```
pub struct Scene<'g> {
    gpu: Rc<RefCell<Shared<'g>>>,
    scene_id: Rc<()>,
    revision: u64,
    motion: Motion,
    size: Size,
    settings: Settings,
    active: Option<Renderer>,
    retiring: Option<Renderer>,
    front: Target,
    frozen: Option<Target>,
    old: Grid,
    first: Grid,
    last: Grid,
    pub state: Stage,
    context: ContextLease<'g>,
}
/// One resource pool per render context and asset root. Multiple outputs share
/// staging, atlas and shader objects; each Scene still owns its own grid,
/// target, and transition state. Like the C++ weak pool, this owns no GL
/// resources after its last scene drops. Explicit ownership avoids a global
/// registry or extending a context lifetime through a thread-local cache.
pub struct ScenePool<'g> {
    context: &'g Offscreen,
    root: PathBuf,
    shared: RefCell<Weak<RefCell<Shared<'g>>>>,
}
impl<'g> ScenePool<'g> {
    pub fn new(context: &'g Offscreen, root: &Path) -> Self {
        Self { context, root: root.to_owned(), shared: RefCell::new(Weak::new()) }
    }
    fn acquire(&self) -> Result<Rc<RefCell<Shared<'g>>>, String> {
        if let Some(existing) = self.shared.borrow().upgrade() {
            return Ok(existing);
        }
        let shared = Rc::new(RefCell::new(Shared::new(self.context, &self.root)?));
        *self.shared.borrow_mut() = Rc::downgrade(&shared);
        Ok(shared)
    }
}
impl<'g> Scene<'g> {
    pub fn new(ctx: &'g Offscreen, root: &Path, size: Size) -> Result<Self, String> {
        Self::new_with_pool(&ScenePool::new(ctx, root), size)
    }
    pub fn new_with_pool(pool: &ScenePool<'g>, size: Size) -> Result<Self, String> {
        let gpu = pool.acquire()?;
        let limit = gpu.borrow().limit;
        if size.w < 1 || size.h < 1 || size.w > limit || size.h > limit {
            return Err("Invalid scene dimensions".into());
        }
        let front = Target::new(size)?;
        let motion = Motion::new();
        let settings = Settings::default();
        Ok(Self {
            context: ContextLease::new(pool.context),
            gpu,
            scene_id: Rc::new(()),
            revision: 0,
            motion,
            size,
            settings,
            active: None,
            retiring: None,
            front,
            frozen: None,
            old: Grid::empty(),
            first: Grid::empty(),
            last: Grid::empty(),
            state: Stage {
                a: 0,
                b: 0,
                mix: 0.,
                t: 0.,
                phase: "",
            },
        })
    }
    /// The committed effect can differ from the playback's saved preference.
    pub fn effect(&self) -> Effect {
        self.settings.effect
    }
    pub fn prepare(&mut self, pic: Picture, s: Settings) -> Result<Prepared<'g>, String> {
        if !s.valid() {
            return Err("Invalid scene settings".into());
        }
        let mut next = Renderer::default();
        {
            let mut gpu = self.gpu.borrow_mut();
            next.upload(pic, &mut gpu)?;
            next.analyze(
                &mut gpu,
                self.size,
                stage(0., &s.motion(), self.size.w).a,
                &s,
            )?;
        }
        check("prepare")?;
        // A second interruption can recycle the previous snapshot, but
        // only once commit has validated the ticket. Preparation may fail
        // or be abandoned, and must leave the visible transition intact.
        let spare = if s.needs_outgoing_frame()
            && self.active.is_some() && self.last.cells != 0
            && self.state.t < 2.7 && self.frozen.is_none()
        {
            Some(Target::new(self.size)?)
        } else {
            None
        };
        Ok(Prepared {
            scene: Rc::downgrade(&self.scene_id), revision: self.revision,
            settings: s, renderer: next, spare,
            _context: ContextLease::new(self.context.get()),
        })
    }
    pub fn handoff(&mut self, pic: Picture, s: Settings) -> Result<(), String> {
        let prepared = self.prepare(pic, s)?;
        self.commit(prepared)
    }
    pub fn commit(&mut self, prepared: Prepared<'g>) -> Result<(), String> {
        if prepared.revision != self.revision
            || !prepared.scene.upgrade().is_some_and(|scene| Rc::ptr_eq(&self.scene_id, &scene)) {
            return Err("Prepared renderer does not belong to the current scene revision".into());
        }
        let Prepared { settings, renderer, spare, .. } = prepared;
        // Instant switches start at the steady stage, so no draw can sample
        // an outgoing frame. Retain the visible scene until ticket validation.
        if !settings.needs_outgoing_frame() {
            self.old = Grid::empty();
            self.first = Grid::empty();
            self.retiring = None;
            self.frozen = None;
        } else if self.active.is_some() && self.last.cells != 0 {
            if self.state.t >= 2.7 {
                self.old = self.last;
                self.frozen = None;
                self.retiring = self.active.take();
                // The outgoing transition samples only its already analyzed
                // GPU grid, never its original decoded CPU pixels again.
                if let Some(retiring) = self.retiring.as_mut() {
                    retiring.picture = None;
                }
            } else {
                let new = spare.or_else(|| self.frozen.take())
                    .expect("validated scene revision has a spare or frozen target");
                self.retiring = None;
                self.old = Grid::empty();
                self.frozen = Some(mem::replace(&mut self.front, new));
                self.old.snapshot = self.frozen.as_ref().unwrap().tex.0;
                self.old.size = self.size;
            }
        }
        self.settings = settings;
        self.active = Some(renderer);
        self.last = Grid::empty();
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    pub fn draw(&mut self, pic: Picture, time: f64) -> Result<(), String> {
        self.revision = self.revision.wrapping_add(1);
        self.state = stage(time, &self.settings.motion(), self.size.w);
        if self.state.t >= 1.25 {
            self.old = Grid::empty();
            self.retiring = None;
            self.frozen = None;
        }
        let active = self
            .active
            .as_mut()
            .ok_or("Scene requires a source handoff")?;
        let mut gpu = self.gpu.borrow_mut();
        active.upload(pic, &mut gpu)?;
        active
            .levels
            .retain(|&cols, _| cols == self.state.a || cols == self.state.b);
        let a = active.analyze(&mut gpu, self.size, self.state.a, &self.settings)?;
        let b = if self.state.b == self.state.a {
            a
        } else {
            active.analyze(&mut gpu, self.size, self.state.b, &self.settings)?
        };
        self.front.bind();
        self.motion.draw(
            &gpu.programs,
            self.old,
            a,
            b,
            &self.state,
            &self.settings,
        );
        self.first = a;
        self.last = b;
        check("draw")
    }
    /// Like the pinned Target::present: keep pixels on-device, and copy this
    /// FBO to GL_BACK on the current drawable of the same rendering context.
    /// Does not swap, read back, or allocate any CPU pixel buffer.
    pub fn blit_current_backbuffer(&self) -> Result<(), String> {
        const READ: u32 = 0x8ca8;
        const DRAW: u32 = 0x8ca9;
        const BACK: u32 = 0x0405;
        const COLOR: u32 = 0x4000;
        let Size {w,h}=self.size;
        unsafe {
            glBindFramebuffer(READ, self.front.fbo.0);
            glBindFramebuffer(DRAW, 0);
            glDrawBuffer(BACK);
            glReadBuffer(ATTACHMENT);
            glBlitFramebuffer(0,0,w,h,0,0,w,h,COLOR,NEAREST);
        }
        let result=check("present");
        unsafe { glBindFramebuffer(FRAMEBUFFER,0); }
        result
    }
    pub fn finish(&self) {
        unsafe {
            glFinish();
        }
    }
    pub fn rgba_readback(&self, top_down: bool) -> Result<Vec<u8>, String> {
        self.front.read(top_down)
    }
    /// One bottom-up desktop readback in BGRA order, directly into the supplied DIB.
    pub fn bgra_readback_into(&self, bytes: &mut [u8]) -> Result<(), String> {
        self.front.read_bgra_into(bytes)
    }
    pub fn capture_grids(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        unsafe { glMemoryBarrier(TEX_UPDATE) }
        for g in [self.old, self.first, self.last] {
            out.extend_from_slice(&g.cols.to_ne_bytes());
            out.extend_from_slice(&g.rows.to_ne_bytes());
            if g.cells == 0 {
                continue;
            }
            let mut values = vec![0f32; g.cols as usize * g.rows as usize * 4];
            unsafe {
                glBindTexture(TEX_2, g.cells);
                glGetTexImage(TEX_2, 0, RGBA, FLOAT, values.as_mut_ptr().cast());
            }
            check("grid readback")?;
            for v in values {
                out.extend_from_slice(&v.to_ne_bytes());
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod dual_resource_tests {
    use super::*;

    #[test]
    #[ignore = "requires an isolated OpenGL 4.3 context"]
    fn external_cut_clears_history_only_above_threshold() {
        let ctx = Offscreen::new().unwrap();
        let mut shared = Shared::new(&ctx, Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut renderer = Renderer::default();
        let size = Size { w: 320, h: 200 };
        // Odd source dimensions exercise integer sample placement as well.
        for (value, clear) in [(60u8, false), (90, false), (121, true), (91, false)] {
            let mut pixels = vec![value; 97 * 55 * 4];
            for pixel in pixels.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
            let frame = Frame::from_surface(97, 55, 1., move |texture| {
                unsafe {
                    glBindTexture(TEX_2, texture);
                    glTexSubImage2D(TEX_2, 0, 0, 0, 97, 55, RGBA, BYTE, pixels.as_ptr().cast());
                }
                check("test surface upload")
            });
            renderer.upload(Rc::new(frame), &mut shared).unwrap();
            if let Some(level) = renderer.levels.get(&32) {
                let grid = level.grid;
                let mut cells = vec![0f32; (grid.cols * grid.rows * 4) as usize];
                unsafe {
                    glMemoryBarrier(TEX_UPDATE);
                    glBindTexture(TEX_2, grid.cells);
                    glGetTexImage(TEX_2, 0, RGBA, FLOAT, cells.as_mut_ptr().cast());
                }
                check("test grid after cut").unwrap();
                assert_eq!(cells.iter().all(|&c| c == 0.), clear, "value {value}");
            }
            renderer.analyze(&mut shared, size, 32, &Settings::default()).unwrap();
        }
    }

    #[test]
    #[ignore = "requires an isolated OpenGL 4.3 context"]
    fn instant_switch_skips_snapshot_and_preserves_stale_ticket_safety() {
        let ctx = Offscreen::new().unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let size = Size { w: 320, h: 200 };
        let pool = ScenePool::new(&ctx, root);
        let mut scene = Scene::new_with_pool(&pool, size).unwrap();
        let mut reference = Scene::new_with_pool(&pool, size).unwrap();
        let pic = Rc::new(Frame::from_owned(320, 200, 1., vec![255; 320 * 200 * 4]));
        for (effect, duration_ms) in [(Effect::None, 1000), (Effect::Wipe, 0), (Effect::Fall, 0)] {
            scene.handoff(pic.clone(), Settings::default()).unwrap();
            scene.draw(pic.clone(), 0.2).unwrap();
            let settings = Settings { effect, duration_ms, mono: true, ..Settings::default() };
            let original = scene.front.tex.0;
            let stale = scene.prepare(pic.clone(), settings.clone()).unwrap();
            assert!(stale.spare.is_none());
            scene.draw(pic.clone(), 0.3).unwrap();
            let before = scene.rgba_readback(false).unwrap();
            assert!(scene.commit(stale).is_err());
            assert!(scene.rgba_readback(false).unwrap() == before);
            let ticket = scene.prepare(pic.clone(), settings.clone()).unwrap();
            assert!(ticket.spare.is_none());
            scene.commit(ticket).unwrap();
            assert_eq!(scene.front.tex.0, original);
            assert!(scene.frozen.is_none() && scene.retiring.is_none());
            scene.draw(pic.clone(), 0.).unwrap();
            reference.handoff(pic.clone(), settings).unwrap();
            reference.draw(pic.clone(), 0.).unwrap();
            assert!(scene.rgba_readback(false).unwrap() == reference.rgba_readback(false).unwrap());
            assert!(scene.capture_grids().unwrap() == reference.capture_grids().unwrap());
        }
    }

    #[test]
    #[ignore = "requires an isolated OpenGL 4.3 context"]
    fn interrupted_switches_reuse_only_retired_targets() {
        let ctx = Offscreen::new().unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let size = Size { w: 320, h: 200 };
        let pool = ScenePool::new(&ctx, root);
        let mut scene = Scene::new_with_pool(&pool, size).unwrap();
        let mut reference = Scene::new_with_pool(&pool, size).unwrap();
        let mut allocations = 0;
        for n in 0..32 {
            let rgba = (0..320 * 200 * 4)
                .map(|i| if i % 4 == 3 { 255 } else { (i / 4 + n * 43) as u8 })
                .collect();
            let pic = Rc::new(Frame::from_owned(320, 200, 1., rgba));
            let s = Settings {
                effect: if n % 2 == 0 { Effect::Fall } else { Effect::Wipe },
                rtl: n % 4 == 1, ..Settings::default()
            };
            let old = scene.front.tex.0;
            let reusable = scene.frozen.as_ref().map(|t| t.tex.0);
            let ticket = scene.prepare(pic.clone(), s.clone()).unwrap();
            allocations += usize::from(ticket.spare.is_some());
            let stale = scene.prepare(pic.clone(), s.clone()).unwrap();
            let mut control = reference.prepare(pic.clone(), s).unwrap();
            // Keep the original fresh-allocation path as a pixel oracle.
            if reference.frozen.is_some() {
                control.spare = Some(Target::new(size).unwrap());
            }
            scene.commit(ticket).unwrap();
            assert!(scene.commit(stale).is_err());
            reference.commit(control).unwrap();
            if let Some(id) = reusable {
                assert_eq!(scene.front.tex.0, id);
                assert_eq!(scene.frozen.as_ref().unwrap().tex.0, old);
            }
            for t in [0., 0.001, 0.6] {
                scene.draw(pic.clone(), t).unwrap();
                reference.draw(pic.clone(), t).unwrap();
                assert!(scene.rgba_readback(false).unwrap() == reference.rgba_readback(false).unwrap(),
                        "interrupted frame changed at switch {n}, t={t}");
            }
        }
        assert_eq!(allocations, 1);
        let pic = scene.active.as_ref().unwrap().picture.clone().unwrap();
        scene.draw(pic, 6.).unwrap();
        assert!(scene.frozen.is_none());
        assert!(scene.retiring.is_none());
    }

    #[test]
    #[ignore = "requires an isolated OpenGL 4.3 context"]
    fn same_context_reuses_shared_source_and_shader_resources() {
        let ctx = Offscreen::new().unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let size = Size { w: 256, h: 160 };
        let pool = ScenePool::new(&ctx, root);
        let mut a = Scene::new_with_pool(&pool, size).unwrap();
        let mut b = Scene::new_with_pool(&pool, size).unwrap();
        let p = Rc::new(Frame::from_owned(256, 160, 1., vec![128; 256*160*4]));
        let draw = Settings { cols: 64, effect: Effect::None, ..Settings::default() };
        a.handoff(p.clone(), draw.clone()).unwrap();
        b.handoff(p.clone(), draw).unwrap();
        a.draw(p.clone(), 3.).unwrap();
        b.draw(p, 3.).unwrap();
        let ids = |s: &Scene<'_>| {
            let gpu = s.gpu.borrow();
            (gpu.programs.analyze.id(), gpu.source.as_ref().unwrap().0.0, gpu.strikes.values().next().unwrap().atlas.0)
        };
        let (a_shader,a_tex,a_strike) = ids(&a);
        let (b_shader,b_tex,b_strike) = ids(&b);
        eprintln!("Concurrent same-context GL objects: analyze {a_shader}/{b_shader}, staging {a_tex}/{b_tex}, atlas {a_strike}/{b_strike}");
        assert_eq!((a_shader,a_tex,a_strike), (b_shader,b_tex,b_strike), "duplicate shared GL objects for two same-context outputs");
        let same = Rc::downgrade(&a.gpu);
        drop(a);
        assert!(same.upgrade().is_some(), "other scene lost the shared resources");
        drop(b);
        assert!(same.upgrade().is_none(), "pool kept shared resources after last scene dropped");
        let next = Scene::new_with_pool(&pool, size).unwrap();
        assert!(next.gpu.borrow().source.is_none(), "recreated scene inherited a dead texture");
        drop(next);
        assert!(pool.shared.borrow().upgrade().is_none());
    }
}
