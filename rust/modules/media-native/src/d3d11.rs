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

// A cloned AVFrame owns the decoder surface and device until the last
// queued picture or scene reference is dropped.
extern "C" {
    fn av_frame_clone(f: *const AvFrame) -> *mut AvFrame;
    fn gf_gpu_matrix(n: *mut Native, f: *mut AvFrame) -> i32;
    fn gf_bridge_new(f: *const AvFrame, matrix: i32) -> *mut c_void;
    fn gf_bridge_free(b: *mut c_void);
    fn gf_bridge_upload(b: *mut c_void, f: *const AvFrame, dest: u32) -> i32;
}

pub struct Texture {
    frame: RawFrame,
    matrix: i32,
    pub size: (i32, i32),
    pub sar: f64,
}
// SAFETY: the clone is immutable. FFmpeg buffer refs are atomic, and
// immediate-context operations take FFmpeg's device lock. The GL bridge
// itself never leaves the rendering thread.
unsafe impl Send for Texture {}
unsafe impl Sync for Texture {}

struct Hardware(NativeSource);
impl FrameSource for Hardware {
    type Raw = RawFrame;
    type Pixels = Texture;
    fn timing(&self) -> StreamTiming {
        self.0.timing()
    }
    fn timing_of(&self, f: &RawFrame) -> FrameTime {
        self.0.timing_of(f)
    }
    fn read_frame(&mut self) -> Result<Option<RawFrame>, String> {
        self.0.read_frame()
    }
    fn rewind(&mut self, t: i64) -> Result<(), String> {
        self.0.rewind(t)
    }
    fn convert(&mut self, f: &RawFrame) -> Result<(Texture, usize), String> {
        self.0.check_stop()?;
        // All metadata is consumed before the borrowed frame is released.
        let matrix = unsafe { gf_gpu_matrix(self.0.ptr(), f.ptr()) };
        if matrix < 0 {
            return Err("Unsupported hardware color or orientation".into());
        }
        let p = unsafe { gf_native_pixels(self.0.ptr(), f.ptr()) };
        let frame = RawFrame(
            NonNull::new(unsafe { av_frame_clone(f.ptr()) })
                .ok_or("Cannot retain decoder surface")?,
        );
        Ok((
            Texture {
                frame,
                matrix,
                size: (p.width, p.height),
                sar: p.sar,
            },
            p.width as usize * p.height as usize * 4,
        ))
    }
}

pub fn stream(path: &Path, start: f64) -> std::io::Result<Stream<Texture>> {
    let owned = path.to_owned();
    Stream::new(display_path(path), start, move |stop| {
        NativeSource::open_backend(&owned, &owned, stop, true).map(Hardware)
    })
}

pub struct Bridge {
    handle: NonNull<c_void>,
    key: ((i32, i32), i32),
}
impl Drop for Bridge {
    fn drop(&mut self) {
        unsafe { gf_bridge_free(self.handle.as_ptr()) }
    }
}
impl Bridge {
    pub fn new(tex: &Texture) -> Result<Self, String> {
        let handle = NonNull::new(unsafe { gf_bridge_new(tex.frame.ptr(), tex.matrix) })
            .ok_or("D3D11/WGL texture sharing unavailable")?;
        Ok(Self {
            handle,
            key: (tex.size, tex.matrix),
        })
    }
    pub fn upload(&mut self, tex: &Texture, dest: u32) -> Result<(), String> {
        if self.key != (tex.size, tex.matrix) {
            *self = Self::new(tex)?;
        }
        // The shim checks the current GL context, device and dimensions.
        let code = unsafe { gf_bridge_upload(self.handle.as_ptr(), tex.frame.ptr(), dest) };
        if code != 0 {
            return Err(format!("D3D11/WGL transfer failed ({code})"));
        }
        Ok(())
    }
}
