// SPDX-License-Identifier: GPL-3.0-or-later
//! Actual FFmpeg/surfaceless EGL implementation of the engine's resource boundary.
use glyphfall_linux_daemon_control::ReplyPeer;
use glyphfall_linux_engine_state::{Backend, EngineState, Timestamp};
use glyphfall_media_clock::{Decoder, Picture, Stream};
use glyphfall_media_native::{open, stream, NativeSource};
use glyphfall_media_postprocess::Frame as Pixels;
use glyphfall_offscreen::{gl::Offscreen, scene};
use glyphwall_settings::{Effect, Settings};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Weak},
};

type Decoded = Arc<Picture<Pixels>>;
struct SharedRgba(Decoded);
impl AsRef<[u8]> for SharedRgba {
    fn as_ref(&self) -> &[u8] {
        &self.0.pixels.rgba
    }
}
#[derive(Clone)]
pub struct Frame {
    pub picture: scene::Picture,
    pub pts: f64,
}
enum Decode {
    Inline(Box<Decoder<NativeSource>>),
    Prefetch(Stream<Pixels>),
}
// A retired decoder leaves large free regions in glibc's worker arenas.
// Return them at stream boundaries only, never in the per-frame path.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
struct ReleasePlaybackHeap;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
impl Drop for ReleasePlaybackHeap {
    fn drop(&mut self) {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: glibc's thread-safe trim takes no pointers. Zero requests
        // no extra padding and only pages unused by the allocator are freed.
        unsafe { malloc_trim(0); }
    }
}
pub struct NativeStream {
    decoder: Decode,
    cache: Option<(Weak<Picture<Pixels>>, Frame)>,
    // Fields drop in declaration order. The worker and cache must go first.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    _release: Option<ReleasePlaybackHeap>,
}
impl NativeStream {
    pub fn still(&self)->bool{
        match &self.decoder{Decode::Inline(d)=>d.still(),Decode::Prefetch(d)=>d.still()}
    }
    pub fn fps(&self)->f64{
        match &self.decoder{Decode::Inline(d)=>d.fps(),Decode::Prefetch(d)=>d.fps()}
    }
}
#[derive(Clone, Copy)]
pub enum Mode {
    /// Deterministic native decoding for headless visual regression samples.
    Inline,
    /// Nonblocking real decoder worker, equivalent to native request readiness.
    Prefetch,
}
pub struct OutputScene<'g> {
    pub size: [i32; 2],
    pub scene: scene::Scene<'g>,
}
pub struct NativeBackend<'g> {
    scenes: scene::ScenePool<'g>,
    mode: Mode,
}
impl<'g> NativeBackend<'g> {
    pub fn new(context: &'g Offscreen, root: PathBuf, mode: Mode) -> Self {
        Self {
            scenes: scene::ScenePool::new(context, &root),
            mode,
        }
    }
}
pub type NativeEngine<'g, P> = EngineState<NativeBackend<'g>, P>;
fn settings(s: Settings) -> scene::Settings {
    scene::Settings {
        effect: match s.effect {
            Effect::Fall => scene::Effect::Fall,
            Effect::Wipe => scene::Effect::Wipe,
            Effect::None => scene::Effect::None,
        },
        duration_ms: s.duration_ms,
        start_cols: s.start_cols,
        cols: s.cols,
        max_cols: s.max_cols,
        rtl: s.rtl,
        mono: s.mono,
        contain: s.contain,
        spaces: s.spaces,
        seed: s.seed,
    }
}
impl<'g> Backend for NativeBackend<'g> {
    type Stream = Rc<RefCell<NativeStream>>;
    type Frame = Frame;
    type Scene = OutputScene<'g>;
    type Prepared = scene::Prepared<'g>;
    fn open_stream(&mut self, path: &Path) -> Result<Self::Stream, String> {
        let decoder = match self.mode {
            Mode::Inline => Decode::Inline(Box::new(open(path)?)),
            Mode::Prefetch => Decode::Prefetch(stream(path, 0.).map_err(|e| e.to_string())?),
        };
        Ok(Rc::new(RefCell::new(NativeStream {
            decoder,
            cache: None,
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            _release: matches!(self.mode, Mode::Prefetch).then(|| ReleasePlaybackHeap),
        })))
    }
    fn stream_error(&mut self, handle: &Self::Stream) -> Option<String> {
        if let Decode::Prefetch(stream) = &handle.borrow().decoder {
            let e = stream.error();
            if !e.is_empty() {
                return Some(e);
            }
        }
        None
    }
    fn frame(&mut self, handle: &Self::Stream, seconds: f64) -> Result<Option<Frame>, String> {
        let mut stream = handle.borrow_mut();
        let decoded = match &mut stream.decoder {
            Decode::Inline(decoder) => Some(decoder.at(seconds)?),
            Decode::Prefetch(decoder) => decoder.at(seconds),
        };
        let Some(decoded) = decoded else {
            return Ok(None);
        };
        let id = Arc::downgrade(&decoded);
        if let Some((old, frame)) = &stream.cache {
            if Weak::ptr_eq(old, &id) {
                return Ok(Some(frame.clone()));
            }
        }
        let pts = decoded.pts;
        let w = i32::try_from(decoded.pixels.width).map_err(|e| e.to_string())?;
        let h = i32::try_from(decoded.pixels.height).map_err(|e| e.to_string())?;
        let sar = decoded.pixels.sar;
        let picture = Rc::new(scene::Frame::from_shared(w, h, sar, SharedRgba(decoded)));
        let frame = Frame { picture, pts };
        stream.cache = Some((id, frame.clone()));
        Ok(Some(frame))
    }
    fn new_scene(&mut self, _: &str, size: [i32; 2]) -> Result<Self::Scene, String> {
        let scene = scene::Scene::new_with_pool(
            &self.scenes,
            scene::Size {
                w: size[0],
                h: size[1],
            },
        )?;
        Ok(OutputScene { size, scene })
    }
    fn scene_size(&self, scene: &Self::Scene) -> [i32; 2] {
        scene.size
    }
    fn prepare(
        &mut self,
        scene: &mut Self::Scene,
        frame: Option<&Frame>,
        draw: Settings,
    ) -> Result<Self::Prepared, String> {
        let frame = frame.ok_or("Invalid RGBA source dimensions or aspect ratio")?;
        scene.scene.prepare(frame.picture.clone(), settings(draw))
    }
    fn handoff(&mut self, scene: &mut Self::Scene, prepared: Self::Prepared, _: Settings) {
        // EngineState does not draw or replace a scene between preparation
        // and consuming its render token; commit performs no allocations.
        scene
            .scene
            .commit(prepared)
            .expect("transaction owns the prepared scene revision");
    }
}

pub struct Sample {
    pub stage: scene::Stage,
    pub pts: f64,
    pub rgba: Vec<u8>,
    pub grids: Vec<u8>,
    pub request_id: u64,
}
fn seconds(from: Timestamp, to: Timestamp) -> f64 {
    (to - from) as f64 / 1e9
}
/// Explicitly sample one output; no compositor queue, due-time scheduling,
/// sleep or native presentation is performed here.
pub fn draw_output<P: ReplyPeer>(
    engine: &mut NativeEngine<'_, P>,
    name: &str,
    wall: Timestamp,
) -> Result<Option<Sample>, String> {
    let stamp = engine.now(wall);
    let screen = engine.screens.get_mut(name).ok_or("Unknown output")?;
    let Some(play) = screen.source.as_ref() else {
        return Ok(None);
    };
    let Some(scene) = screen.scene.as_mut() else {
        return Ok(None);
    };
    let play = play.borrow();
    let age = seconds(play.origin, stamp);
    let elapsed = if screen.dirty && scene.scene.effect() != scene::Effect::None && age < 0.002 {
        0.
    } else {
        age.max(0.)
    };
    let frame = match (engine.paused, &screen.picture) {
        (true, Some(f)) => Some(f.clone()),
        _ => engine.backend.frame(&play.stream, elapsed)?,
    };
    if let Some(error) = engine.backend.stream_error(&play.stream) {
        return Err(error);
    }
    let Some(frame) = frame else { return Ok(None) };
    let age = seconds(screen.transition_origin, stamp).max(0.);
    let animation = if screen.dirty && age < 0.002 { 0. } else { age };
    scene.scene.draw(frame.picture.clone(), animation)?;
    scene.scene.finish();
    let sample = Sample {
        stage: scene::Stage {
            a: scene.scene.state.a,
            b: scene.scene.state.b,
            mix: scene.scene.state.mix,
            t: scene.scene.state.t,
            phase: scene.scene.state.phase,
        },
        pts: frame.pts,
        rgba: scene.scene.rgba_readback(true)?,
        grids: scene.scene.capture_grids()?,
        request_id: play.id,
    };
    screen.picture = Some(frame);
    screen.dirty = false;
    screen.shown = stamp;
    Ok(Some(sample))
}
