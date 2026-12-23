// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared native capture adapter: EGL/WGL rendering with the recovered FFmpeg decoder.
use glyphfall_media_clock::{Decoder, Picture};
use glyphfall_media_native::{open, NativeSource};
use glyphfall_media_postprocess::Frame as Pixels;
use glyphfall_offscreen::{gl::Offscreen, scene};
use glyphwall_capture::Size;
use glyphwall_capture_run::{self as runner, Backend, Graphics, Result, Stage};
use glyphwall_cli::Output;
use glyphwall_settings::{Options, Settings};
use std::{
    cell::OnceCell,
    path::Path,
    rc::Rc,
    sync::{Arc, Weak},
};

#[cfg(windows)]
const GRAPHICS_BACKEND: &str = "WGL";
#[cfg(not(windows))]
const GRAPHICS_BACKEND: &str = "surfaceless EGL";

struct Renderer<'a> {
    scene: scene::Scene<'a>,
    gl: &'a Offscreen,
    native_path: Option<fn(&Path) -> std::path::PathBuf>,
}
type Decoded = Arc<Picture<Pixels>>;
struct SharedRgba(Decoded);
impl AsRef<[u8]> for SharedRgba {
    fn as_ref(&self) -> &[u8] {
        &self.0.pixels.rgba
    }
}

#[derive(Default)]
struct PictureCache(Option<(Weak<Picture<Pixels>>, scene::Picture)>);
impl PictureCache {
    fn view(&mut self, source: Decoded) -> Result<Ready> {
        let identity = Arc::downgrade(&source);
        let pts = source.pts;
        if let Some((old, frame)) = &self.0 {
            if Weak::ptr_eq(old, &identity) {
                return Ok((Rc::clone(frame), pts));
            }
        }
        let pixels = &source.pixels;
        let w = i32::try_from(pixels.width).map_err(runner::runtime_error)?;
        let h = i32::try_from(pixels.height).map_err(runner::runtime_error)?;
        let sar = pixels.sar;
        let frame = Rc::new(scene::Frame::from_shared(w, h, sar, SharedRgba(source)));
        self.0 = Some((identity, Rc::clone(&frame)));
        Ok((frame, pts))
    }
}

struct NativeDecoder {
    decoder: Decoder<NativeSource>,
    cached: PictureCache,
}
type Ready = (scene::Picture, f64);
impl Backend for Renderer<'_> {
    type Decoder = NativeDecoder;
    type Frame = Ready;
    fn open_decoder(&mut self, path: &Path) -> Result<NativeDecoder> {
        Ok(NativeDecoder {
            decoder: match self.native_path {
                Some(resolve) => glyphfall_media_native::open_labeled(&resolve(path), path),
                None => open(path),
            }.map_err(runner::runtime_error)?,
            cached: PictureCache::default(),
        })
    }
    fn at(&mut self, d: &mut NativeDecoder, t: f64) -> Result<Ready> {
        let picture = d.decoder.at(t).map_err(runner::runtime_error)?;
        d.cached.view(picture)
    }
    fn presentation_seconds(f: &Ready) -> f64 {
        f.1
    }
    fn handoff(&mut self, f: &Ready, s: Settings) -> Result<()> {
        let effect = match s.effect {
            glyphwall_settings::Effect::Fall => scene::Effect::Fall,
            glyphwall_settings::Effect::Wipe => scene::Effect::Wipe,
            glyphwall_settings::Effect::None => scene::Effect::None,
        };
        self.scene
            .handoff(
                Rc::clone(&f.0),
                scene::Settings {
                    effect,
                    duration_ms: s.duration_ms,
                    start_cols: s.start_cols,
                    cols: s.cols,
                    max_cols: s.max_cols,
                    rtl: s.rtl,
                    mono: s.mono,
                    contain: s.contain,
                    spaces: s.spaces,
                    seed: s.seed,
                },
            )
            .map_err(runner::runtime_error)
    }
    fn draw(&mut self, f: &Ready, t: f64) -> Result<()> {
        self.scene
            .draw(Rc::clone(&f.0), t)
            .map_err(runner::runtime_error)
    }
    fn finish(&mut self) {
        self.scene.finish();
    }
    fn stage(&self) -> Stage {
        let s = &self.scene.state;
        Stage {
            phase: s.phase.to_string(),
            a: s.a,
            b: s.b,
            mix: s.mix,
        }
    }
    fn graphics(&self) -> Graphics {
        Graphics {
            backend: GRAPHICS_BACKEND,
            gpu: self.gl.renderer(),
            gl: self.gl.version(),
        }
    }
    fn read_rgba(&mut self) -> Result<Vec<u8>> {
        self.scene
            .rgba_readback(true)
            .map_err(runner::runtime_error)
    }
    fn read_grids(&mut self) -> Result<Vec<u8>> {
        self.scene.capture_grids().map_err(runner::runtime_error)
    }
}
/// Invoke the existing native capture path without creating a desktop host,
/// listener, or separate process. The offscreen context is released on return.
pub fn capture(options: &Options, root: &Path) -> Result<Output> {
    capture_with_native_paths(options, root, None)
}

/// Optional native path projection used only by Unix argv with non-UTF-8 bytes.
/// The shared planner continues to validate settings and preserve error order.
pub fn capture_with_native_paths(
    options: &Options, root: &Path, resolve: Option<fn(&Path) -> std::path::PathBuf>,
) -> Result<Output> {
    let directory = resolve.map(|native| native(Path::new(options.get("dir", ""))));
    let context = OnceCell::new();
    runner::capture_to(options, root, directory.as_deref(), |root, size: Size| {
        let gl = context
            .get_or_init(|| Offscreen::new().map_err(runner::runtime_error))
            .as_ref()
            .map_err(Clone::clone)?;
        let scene = scene::Scene::new(
            gl,
            root,
            scene::Size {
                w: size.width,
                h: size.height,
            },
        )
        .map_err(runner::runtime_error)?;
        Ok(Renderer { scene, gl, native_path: resolve })
    })
}

#[cfg(test)]
mod copy_tests {
    use super::*;

    fn photo(seed: u8) -> Decoded {
        Arc::new(Picture {
            pixels: Pixels {
                width: 4,
                height: 2,
                sar: 1.5,
                rgba: vec![seed; 32],
            },
            rgba_bytes: 32,
            pts: f64::from(seed),
            duration: 0.25,
        })
    }

    #[test]
    fn shared_picture_borrows_original_buffer_and_preserves_identity() {
        let original = photo(42);
        let addr = original.pixels.rgba.as_ptr();
        let mut cache = PictureCache::default();

        let (first, pts) = cache.view(Arc::clone(&original)).unwrap();
        assert_eq!(pts, 42.0);
        assert_eq!((first.w, first.h, first.sar), (4, 2, 1.5));
        assert_eq!(first.rgba().as_ptr(), addr);

        let (again, _) = cache.view(Arc::clone(&original)).unwrap();
        assert!(Rc::ptr_eq(&first, &again));
        drop(original);

        let (later, _) = cache.view(photo(41)).unwrap();
        assert!(!Rc::ptr_eq(&first, &later));
        assert_eq!(first.rgba(), &[42; 32]);
        assert_eq!(first.rgba().as_ptr(), addr);
        assert_eq!(later.rgba(), &[41; 32]);
    }

    #[test]
    #[ignore = "set GLYPHFALL_CAPTURE_TEST_VIDEO to the original examples/media/motion.mp4"]
    fn real_ffmpeg_frames_use_original_allocation() {
        let path = std::env::var_os("GLYPHFALL_CAPTURE_TEST_VIDEO").expect("fixture path");
        let mut decoder = open(Path::new(&path)).unwrap();
        let mut cache = PictureCache::default();
        let times = [
            0., 0., 0.001, 0.03, 0.07, 0.18, 0.18, 0.181, 1.01, 2., 4.99, 5.05, 6.0, 6.0,
        ];
        let mut prev: Option<(Decoded, scene::Picture)> = None;
        let (mut reused, mut bridged, mut eliminated_bytes) = (0, 0, 0usize);
        for seconds in times {
            let p = decoder.at(seconds).unwrap();
            let (frame, pts) = cache.view(Arc::clone(&p)).unwrap();
            assert_eq!(pts.to_bits(), p.pts.to_bits());
            assert_eq!(frame.rgba().len(), p.pixels.rgba.len());
            assert_eq!(frame.rgba().as_ptr(), p.pixels.rgba.as_ptr());
            if let Some((last, wrapped)) = &prev {
                let reuse = Arc::ptr_eq(&p, last);
                assert_eq!(reuse, Rc::ptr_eq(&frame, wrapped));
                if reuse {
                    reused += 1;
                }
            }
            if prev.as_ref().is_none_or(|(last, _)| !Arc::ptr_eq(last, &p)) {
                bridged += 1;
                eliminated_bytes += frame.rgba().len();
            }
            prev = Some((p, frame));
        }
        assert!(reused > 0 && bridged > 1);
        println!("{} FFmpeg queries, {bridged} distinct picture handoffs, {reused} buffer reuses; eliminated {bridged} RGBA clones ({eliminated_bytes} bytes); 0 capture bridge RGBA copies", times.len());
    }
}
