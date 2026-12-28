// SPDX-License-Identifier: GPL-3.0-or-later
use super::{Backend, Display, Effect, Output, Settings, Size};
use glyphfall_media_clock::{Picture as Decoded, Stream};
use glyphfall_media_postprocess::Frame as Pixels;
use glyphfall_offscreen::{gl::Offscreen, scene};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Weak},
};

type Sample = Decoded<Pixels>;
struct SharedRgba(Arc<Sample>);
impl AsRef<[u8]> for SharedRgba {
    fn as_ref(&self) -> &[u8] {
        &self.0.pixels.rgba
    }
}
#[derive(Clone)]
pub struct Frame {
    pic: scene::Picture,
    pts: f64,
}
pub struct Feed {
    timing: Option<Stream<Pixels>>,
    #[cfg(all(windows, feature = "experimental-d3d11"))]
    gpu: Option<SurfaceFeed>,
    old: Option<(Weak<Sample>, Frame)>,
}
#[cfg(all(windows, feature = "experimental-d3d11"))]
use glyphfall_media_native::d3d11;
#[cfg(all(windows, feature = "experimental-d3d11"))]
struct SurfaceFeed {
    timing: Stream<d3d11::Texture>,
    path: PathBuf,
    bridge: Option<Rc<std::cell::RefCell<d3d11::Bridge>>>,
    old: Option<(Weak<Decoded<d3d11::Texture>>, Frame)>,
    failed: Rc<std::cell::Cell<bool>>,
}
#[cfg(all(windows, feature = "experimental-d3d11"))]
impl SurfaceFeed {
    fn frame(&mut self, time: f64) -> Result<Option<Frame>, String> {
        let error = self.timing.error();
        if !error.is_empty() {
            return Err(error);
        }
        if self.failed.get() {
            return Err("GPU upload failed".into());
        }
        let Some(f) = self.timing.at(time) else {
            return Ok(None);
        };
        let id = Arc::downgrade(&f);
        if let Some((prev, frame)) = &self.old {
            if Weak::ptr_eq(prev, &id) {
                return Ok(Some(frame.clone()));
            }
        }
        if self.bridge.is_none() {
            let b = d3d11::Bridge::new(&f.pixels)?;
            self.bridge = Some(Rc::new(std::cell::RefCell::new(b)));
            eprintln!("Glyphfall D3D11VA/WGL active");
        }
        let bridge = self.bridge.as_ref().unwrap().clone();
        let failed = self.failed.clone();
        let (w, h) = f.pixels.size;
        let pts = f.pts;
        let pic = scene::Frame::from_surface(w, h, f.pixels.sar, move |dst| {
            let result = bridge.borrow_mut().upload(&f.pixels, dst);
            if result.is_err() {
                failed.set(true);
            }
            result
        });
        let out = Frame {
            pic: Rc::new(pic),
            pts,
        };
        self.old = Some((id, out.clone()));
        Ok(Some(out))
    }
}
pub struct GpuMedia<'g> {
    pub gl: &'g Offscreen,
    pub root: PathBuf,
}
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
impl<'g> Backend for GpuMedia<'g> {
    type Stream = Feed;
    type Frame = Frame;
    type Scene = scene::Scene<'g>;
    fn open(&mut self, path: &Path, start: f64) -> Result<Feed, String> {
        #[cfg(all(windows, feature = "experimental-d3d11"))]
        if std::env::var_os("GLYPHFALL_D3D11").as_deref() == Some(std::ffi::OsStr::new("1"))
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
        {
            if let Ok(timing) = d3d11::stream(path, start) {
                let gpu = SurfaceFeed {
                    timing,
                    path: path.to_owned(),
                    bridge: None,
                    old: None,
                    failed: Default::default(),
                };
                return Ok(Feed {
                    timing: None,
                    old: None,
                    gpu: Some(gpu),
                });
            }
        }
        let timing = glyphfall_media_native::stream(path, start).map_err(|e| e.to_string())?;
        Ok(Feed {
            timing: Some(timing),
            old: None,
            #[cfg(all(windows, feature = "experimental-d3d11"))]
            gpu: None,
        })
    }
    fn frame(&mut self, s: &mut Feed, time: f64) -> Result<Option<Frame>, String> {
        #[cfg(all(windows, feature = "experimental-d3d11"))]
        if let Some(gpu) = &mut s.gpu {
            match gpu.frame(time) {
                Ok(frame) => return Ok(frame),
                Err(e) => {
                    eprintln!("Glyphfall GPU fallback: {e}");
                    s.timing = Some(
                        glyphfall_media_native::stream(&gpu.path, time)
                            .map_err(|e| e.to_string())?,
                    );
                    s.gpu = None;
                }
            }
        }
        let timing = s.timing.as_ref().unwrap();
        let e = timing.error();
        if !e.is_empty() {
            return Err(e);
        }
        let Some(f) = timing.at(time) else {
            return Ok(None);
        };
        let id = Arc::downgrade(&f);
        if let Some((old, frame)) = &s.old {
            if Weak::ptr_eq(old, &id) {
                return Ok(Some(frame.clone()));
            }
        }
        let w = i32::try_from(f.pixels.width).map_err(|e| e.to_string())?;
        let h = i32::try_from(f.pixels.height).map_err(|e| e.to_string())?;
        let sar = f.pixels.sar;
        let pts = f.pts;
        let out = Frame {
            pic: Rc::new(scene::Frame::from_shared(w, h, sar, SharedRgba(f))),
            pts,
        };
        s.old = Some((id, out.clone()));
        Ok(Some(out))
    }
    fn pts(&self, f: &Frame) -> f64 {
        f.pts
    }
    fn same(&self, a: &Frame, b: &Frame) -> bool {
        Rc::ptr_eq(&a.pic, &b.pic)
    }
    fn still(&self, s: &Feed) -> bool {
        #[cfg(all(windows, feature = "experimental-d3d11"))]
        if let Some(gpu) = &s.gpu {
            return gpu.timing.still();
        }
        s.timing.as_ref().unwrap().still()
    }
    fn fps(&self, s: &Feed) -> f64 {
        #[cfg(all(windows, feature = "experimental-d3d11"))]
        if let Some(gpu) = &s.gpu {
            return gpu.timing.fps();
        }
        s.timing.as_ref().unwrap().fps()
    }
    fn scene(&mut self, (w, h): Size, f: &Frame, s: Settings) -> Result<Self::Scene, String> {
        let mut scene = scene::Scene::new(self.gl, &self.root, scene::Size { w, h })?;
        self.handoff(&mut scene, f, s)?;
        Ok(scene)
    }
    fn handoff(&mut self, scene: &mut Self::Scene, f: &Frame, s: Settings) -> Result<(), String> {
        scene.handoff(f.pic.clone(), settings(s))
    }
    fn adjust_at(
        &mut self,
        scene: &mut Self::Scene,
        f: &Frame,
        s: Settings,
        clock: &mut dyn FnMut() -> super::Stamp,
    ) -> Result<super::Stamp, String> {
        let prepared = scene.prepare(f.pic.clone(), settings(s))?;
        let stamp = clock();
        scene.commit(prepared)?;
        Ok(stamp)
    }
    fn stage(&self, s: &Self::Scene) -> f64 {
        s.state.t
    }
    fn phase(&self, s: &Self::Scene) -> &str {
        s.state.phase
    }
    fn draw(&mut self, s: &mut Self::Scene, f: &Frame, t: f64) -> Result<(), String> {
        s.draw(f.pic.clone(), t)
    }
}

/// No OS surface. Uses actual native FFmpeg + EGL/WGL and the exact same BGRA readback.
pub struct Headless {
    pub size: Size,
    pub frames: u64,
    pub digest: u64,
    buf: Vec<u8>,
}
impl Headless {
    pub fn new(size: Size) -> Self {
        Self {
            size,
            frames: 0,
            digest: 0xcbf2_9ce4_8422_2325,
            buf: Vec::new(),
        }
    }
}
impl Display<scene::Scene<'_>> for Headless {
    fn output(&mut self) -> Output {
        Output {
            size: self.size,
            ready: true,
            generation: 0,
        }
    }
    fn begin(&mut self) {}
    fn submit(&mut self, s: &scene::Scene<'_>, (w, h): Size) -> Result<(), String> {
        let bytes = (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or("Invalid frame size")?;
        self.buf.resize(bytes, 0);
        s.bgra_readback_into(&mut self.buf)?;
        for &b in &self.buf {
            self.digest = (self.digest ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
        Ok(())
    }
    fn present(&mut self) -> f64 {
        self.frames += 1;
        0.
    }
    // Headless callers retain their last result for verification.
    fn idle(&mut self) {}
    fn hide(&mut self) {
        self.buf.clear();
    }
    fn retry(&mut self) {}
}

#[cfg(all(windows, target_pointer_width = "64"))]
pub mod windows {
    use super::*;
    use glyphfall_win_present::{
        native::{BgraFrame, Native},
        Presentation,
    };
    pub struct Desktop(pub Presentation<Native>);
    impl Desktop {
        pub fn new() -> Result<Self, String> {
            Ok(Self(Presentation::desktop()?))
        }
        /// No IPC in this bounded launcher. Used only by the owning GUI thread.
        pub fn dispatch(&mut self, ms: i32) -> Result<bool, String> {
            unsafe { self.0.dispatch(0, ms) }
        }
        pub fn visible(&self) -> bool {
            self.0.visible()
        }
    }
    impl Display<scene::Scene<'_>> for Desktop {
        fn output(&mut self) -> Output {
            let o = self.0.outputs();
            Output {
                size: o.size,
                ready: o.ready,
                generation: self.0.generation(),
            }
        }
        fn begin(&mut self) {
            self.0.begin();
        }
        fn submit(&mut self, s: &scene::Scene<'_>, size: Size) -> Result<(), String> {
            self.0.submit(
                size,
                BgraFrame::Readback(&mut |out| s.bgra_readback_into(out)),
            )
        }
        fn present(&mut self) -> f64 {
            let start = std::time::Instant::now();
            self.0.present();
            start.elapsed().as_secs_f64() * 1000.
        }
        fn idle(&mut self) {
            self.0.platform.release_readback();
        }
        fn hide(&mut self) {
            self.0.hide();
        }
        fn retry(&mut self) {
            self.0.retry();
        }
    }
}

#[cfg(all(test, windows, feature = "experimental-d3d11"))]
mod surface_tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn hardware(path: &Path) -> Feed {
        Feed {
            timing: None,
            old: None,
            gpu: Some(SurfaceFeed {
                timing: d3d11::stream(path, 0.).unwrap(),
                path: path.to_owned(),
                bridge: None,
                old: None,
                failed: Default::default(),
            }),
        }
    }

    fn wait(b: &mut GpuMedia<'_>, feed: &mut Feed, t: f64, pts: f64) -> Frame {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(f) = b.frame(feed, t).unwrap() {
                if (f.pts - pts).abs() < 1e-7 {
                    return f;
                }
            }
            assert!(Instant::now() < until, "frame timeout at {t}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    #[ignore = "requires WGL interop, D3D11VA and GLYPHFALL_FIXTURES"]
    fn compare_fall_grids_loop_and_device_fallback() {
        let fixtures = PathBuf::from(std::env::var_os("GLYPHFALL_FIXTURES").unwrap());
        let path = fixtures.join("motion.mp4");
        let ctx = Offscreen::new().unwrap();
        let mut b = GpuMedia {
            gl: &ctx,
            root: fixtures.parent().unwrap().parent().unwrap().to_owned(),
        };
        let mut hw = hardware(&path);
        let mut sw = Feed {
            timing: Some(glyphfall_media_native::stream(&path, 0.).unwrap()),
            old: None,
            gpu: None,
        };
        let mut reference = glyphfall_media_native::open(&path).unwrap();
        let mut scenes = None;
        let settings = Settings {
            effect: Effect::Fall,
            duration_ms: 1600,
            mono: true,
            rtl: true,
            ..Settings::default()
        };
        for i in 0..96 {
            let t = i as f64 / 30.;
            let pts = reference.at(t).unwrap().pts;
            let a = wait(&mut b, &mut hw, t, pts);
            assert!(hw.gpu.is_some(), "unexpected software fallback");
            let c = wait(&mut b, &mut sw, t, pts);
            let (left, right) = scenes.get_or_insert_with(|| {
                (
                    b.scene((640, 400), &a, settings).unwrap(),
                    b.scene((640, 400), &c, settings).unwrap(),
                )
            });
            b.draw(left, &a, t).unwrap();
            b.draw(right, &c, t).unwrap();
            assert!(
                left.capture_grids().unwrap() == right.capture_grids().unwrap(),
                "grid mismatch {i}"
            );
            assert!(
                left.rgba_readback(false).unwrap() == right.rgba_readback(false).unwrap(),
                "pixel mismatch {i}"
            );
        }
        // A failed upload requests software decoding at the current playback time.
        hw.gpu.as_ref().unwrap().failed.set(true);
        let t = 3.2;
        let pts = reference.at(t).unwrap().pts;
        let f = wait(&mut b, &mut hw, t, pts);
        assert!(hw.gpu.is_none());
        assert_eq!(f.pic.rgba(), reference.at(t).unwrap().pixels.rgba);
    }
}
