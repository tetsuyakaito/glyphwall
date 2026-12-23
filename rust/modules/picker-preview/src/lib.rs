// SPDX-License-Identifier: GPL-3.0-or-later
//! Synchronous preview job on an owner-provided worker thread. Qt owns queue delivery.
use glyphfall_media_clock::Picture;
use glyphfall_media_native::{open, stream};
use glyphfall_media_postprocess::Frame as Pixels;
use glyphfall_offscreen::{gl::Offscreen, scene};
use glyphfall_preview_clock::*;
use glyphwall_settings::{parse_config, Effect, Settings};
use serde::Deserialize;
use serde_json::Value;
use std::{
    ffi::c_void,
    panic::catch_unwind,
    path::{Path, PathBuf},
    rc::Rc,
    slice,
    sync::{Arc, Weak},
    thread,
    time::{Duration, Instant},
};

type Decoded = Arc<Picture<Pixels>>;
struct Shared(Decoded);
impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0.pixels.rgba
    }
}
#[derive(Default)]
struct Frames(Option<(Weak<Picture<Pixels>>, scene::Picture)>);
impl Frames {
    fn view(&mut self, decoded: Decoded) -> scene::Picture {
        let weak = Arc::downgrade(&decoded);
        if let Some((identity, frame)) = &self.0 {
            if Weak::ptr_eq(&weak, identity) {
                return Rc::clone(frame);
            }
        }
        let p = &decoded.pixels;
        // Decoder owns and validates the FFmpeg RGBA allocation.
        let frame = Rc::new(scene::Frame::from_shared(
            p.width as i32,
            p.height as i32,
            p.sar,
            Shared(decoded),
        ));
        self.0 = Some((weak, Rc::clone(&frame)));
        frame
    }
}
fn scene_settings(s: Settings) -> scene::Settings {
    scene::Settings {
        effect: match s.effect {
            Effect::None => scene::Effect::None,
            Effect::Wipe => scene::Effect::Wipe,
            Effect::Fall => scene::Effect::Fall,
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
#[derive(Deserialize)]
struct Job {
    root: PathBuf,
    source: PathBuf,
    outgoing: PathBuf,
    old_time: Option<f64>,
    width: i32,
    height: i32,
    settings: Value,
    old_settings: Value,
}
type IsCurrent = extern "C" fn(*mut c_void) -> i32;
#[allow(clippy::type_complexity)]
type Emit =
    extern "C" fn(*mut c_void, *const u8, usize, i32, i32, f64, *const u8, usize, f64, i32) -> i32;
struct Call {
    data: *mut c_void,
    is_current: IsCurrent,
    emit: Emit,
}
impl Call {
    fn current(&self) -> bool {
        (self.is_current)(self.data) != 0
    }
}
fn outgoing(path: &Path, t: f64, callbacks: &Call) -> Result<Option<Decoded>, String> {
    if !can_seek_outgoing(path.as_os_str().is_empty(), t) {
        return Ok(None);
    }
    let media = stream(path, t).map_err(|e| e.to_string())?;
    let cutoff = Instant::now() + Duration::from_secs(2);
    while callbacks.current() && Instant::now() < cutoff && media.error().is_empty() {
        if let Some(pic) = media.at(t) {
            if accepts_outgoing(media.still(), pic.pts, pic.duration, t) {
                return Ok(Some(pic));
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok(None)
}
fn render(job: Job, callbacks: &Call) -> Result<(), String> {
    validate_size(job.width, job.height).map_err(str::to_owned)?;
    let settings = parse_config(&job.settings)?;
    let transition = PreviewClock::new(
        settings.effect == Effect::None,
        settings.duration_ms,
        true,
        settings.fps,
    );
    let previous = if transition.transition > 0. {
        outgoing(&job.outgoing, job.old_time.unwrap_or(f64::NAN), callbacks)?
    } else {
        None
    };
    if !callbacks.current() {
        return Ok(());
    }
    let gl = Offscreen::new()?;
    if !callbacks.current() {
        return Ok(());
    }
    let assets = |error| format!("Check shaders and fonts under GLYPHFALL_ROOT. {error}");
    let media_error = |error| format!("Choose a readable image or video. {error}");
    let draw_error = |error| format!("Check the GPU driver and renderer assets. {error}");
    let mut scene = scene::Scene::new(
        &gl,
        &job.root,
        scene::Size {
            w: job.width,
            h: job.height,
        },
    )
    .map_err(assets)?;
    let note = transition.note(previous.is_some());
    if let Some(old) = previous {
        let mut old_settings = parse_config(&job.old_settings)?;
        old_settings.effect = Effect::None;
        let previous_frame = Frames::default().view(old);
        scene
            .handoff(Rc::clone(&previous_frame), scene_settings(old_settings))
            .map_err(assets)?;
        scene.draw(previous_frame, 0.).map_err(assets)?;
    }
    if !callbacks.current() {
        return Ok(());
    }
    let mut decoder = open(&job.source).map_err(media_error)?;
    if !callbacks.current() {
        return Ok(());
    }
    let clock = PreviewClock::new(
        settings.effect == Effect::None,
        settings.duration_ms,
        decoder.still(),
        settings.fps,
    );
    let mut frames = Frames::default();
    let base = decoder.at(0.).map_err(assets)?;
    scene
        .handoff(frames.view(base), scene_settings(settings))
        .map_err(assets)?;
    scene.finish();
    let start = Instant::now();
    let mut elapsed = 0.;
    while callbacks.current() {
        let frame = decoder.at(elapsed).map_err(media_error)?;
        if !callbacks.current() {
            return Ok(());
        }
        scene
            .draw(frames.view(frame), elapsed)
            .map_err(draw_error)?;
        let rgba = scene.rgba_readback(true).map_err(draw_error)?;
        let done = clock.done(elapsed);
        let delay = (clock.next_deadline(elapsed) - start.elapsed().as_secs_f64()).max(0.);
        let action = (callbacks.emit)(
            callbacks.data,
            rgba.as_ptr(),
            rgba.len(),
            job.width,
            job.height,
            clock.progress(elapsed),
            note.as_ptr(),
            note.len(),
            delay,
            i32::from(done),
        );
        if action < 0 {
            return Err("Cannot deliver preview frame.".into());
        }
        if action == 0 || done {
            return Ok(());
        }
        elapsed = clock.after_backpressure(start.elapsed().as_secs_f64());
    }
    Ok(())
}

/// # Safety
/// input/len form an immutable Rust slice valid for this call. error_len must
/// be writable and must not alias input. Callbacks must never unwind or retain
/// borrowed byte pointers and context must stay valid during all callbacks.
/// A non-null returned error buffer must be released by gf_preview_free.
#[no_mangle]
pub unsafe extern "C" fn gf_preview_run(
    input: *const u8,
    len: usize,
    context: *mut c_void,
    is_current: Option<IsCurrent>,
    emit: Option<Emit>,
    error_len: *mut usize,
) -> *mut u8 {
    if error_len.is_null() {
        return std::ptr::null_mut();
    }
    *error_len = 0;
    let result = catch_unwind(|| {
        if input.is_null() || len > isize::MAX as usize {
            return Err("Invalid preview request.".into());
        }
        let callbacks = Call {
            data: context,
            is_current: is_current.ok_or("Missing preview cancellation callback.")?,
            emit: emit.ok_or("Missing preview frame callback.")?,
        };
        let job =
            serde_json::from_slice(slice::from_raw_parts(input, len)).map_err(|e| e.to_string())?;
        render(job, &callbacks)
    })
    .unwrap_or_else(|_| Err("Rust preview failed.".into()));
    match result {
        Ok(()) => std::ptr::null_mut(),
        Err(error) => {
            let bytes = error.into_bytes().into_boxed_slice();
            *error_len = bytes.len();
            Box::into_raw(bytes).cast::<u8>()
        }
    }
}
/// # Safety
/// ptr and len must be a matching unfreed pointer and length from gf_preview_run.
#[no_mangle]
pub unsafe extern "C" fn gf_preview_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
    }
}

// Keep the settings ABI in the same static library as the preview ABI.
pub use glyphfall_picker_settings::{gf_picker_settings_free, gf_picker_settings_request};
