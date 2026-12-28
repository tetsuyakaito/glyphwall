// SPDX-License-Identifier: GPL-3.0-or-later
//! Experimental single-threaded NV12 surface decoder. No automatic selection in playback.
use super::*;

extern "C" {
    fn gf_surface_info(f: *const AvFrame, w: *mut i32, h: *mut i32) -> i32;
    fn gf_surface_compare(gpu: *const AvFrame, cpu: *const AvFrame) -> i32;
}

pub struct Decoder {
    source: NativeSource,
    current: Option<RawFrame>,
}

pub struct Surface<'a> {
    frame: &'a RawFrame,
    pub size: (i32, i32),
    pub time: FrameTime,
}

impl Decoder {
    pub fn open(path: &Path, stop: Arc<AtomicBool>) -> Result<Self, String> {
        if stop.load(Ordering::SeqCst) {
            return Err("Playback stopped".into());
        }
        let source = NativeSource::open_backend(path, path, stop, true)?;
        Ok(Self {
            source,
            current: None,
        })
    }

    pub fn timing(&self) -> StreamTiming {
        self.source.timing()
    }

    pub fn rewind(&mut self) -> Result<(), String> {
        self.current = None;
        self.source.rewind(self.timing().start_time.unwrap_or(0))
    }

    /// Borrow one surface at a time so a consumer cannot exhaust the decoder pool.
    pub fn next_surface(&mut self) -> Result<Option<Surface<'_>>, String> {
        self.current = None;
        self.current = self.source.read_frame()?;
        let Some(frame) = self.current.as_ref() else {
            return Ok(None);
        };
        let (mut w, mut h) = (0, 0);
        // The frame owns its hardware context. The shim only writes the two dimensions.
        checked(
            unsafe { gf_surface_info(frame.ptr(), &mut w, &mut h) },
            "Validate NV12 surface",
        )?;
        Ok(Some(Surface {
            frame,
            size: (w, h),
            time: self.source.timing_of(frame),
        }))
    }
}

/// Diagnostic readback only. Never called by next_surface.
pub fn verify(path: &Path, loops: usize) -> Result<usize, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let mut gpu = Decoder::open(path, stop.clone())?;
    let mut cpu = NativeSource::open(path, path, stop)?;
    let mut count = 0;
    for pass in 0..loops {
        if pass != 0 {
            gpu.rewind()?;
            cpu.rewind(cpu.timing().start_time.unwrap_or(0))?;
        }
        let start = count;
        while let Some(surface) = gpu.next_surface()? {
            let reference = cpu.read_frame()?.ok_or("Early software EOF")?;
            let t = cpu.timing_of(&reference);
            if t.best_effort_timestamp != surface.time.best_effort_timestamp
                || t.duration != surface.time.duration
            {
                return Err(format!("Timing mismatch on frame {count}"));
            }
            // Both AVFrames remain owned for this synchronous comparison.
            checked(
                unsafe { gf_surface_compare(surface.frame.ptr(), reference.ptr()) },
                &format!("NV12 comparison at frame {count}"),
            )?;
            count += 1;
        }
        if count == start || cpu.read_frame()?.is_some() {
            return Err("Empty stream or early hardware EOF".into());
        }
    }
    Ok(count)
}
