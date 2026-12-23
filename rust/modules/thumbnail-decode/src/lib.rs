// SPDX-License-Identifier: GPL-3.0-or-later
//! C ABI for accessing a first-frame RGBA buffer for unchanged Qt thumbnail painting.
#[cfg(any(unix, windows))]
mod ffi {
    use glyphfall_media_clock::Picture;
    use glyphfall_media_native::open;
    use glyphfall_media_postprocess::Frame;
    use std::{
        ffi::c_void,
        panic::catch_unwind,
        path::Path,
        ptr, slice,
        sync::Arc,
    };

    #[repr(C)]
    pub struct FrameView {
        owner: *const c_void,
        rgba: *const u8,
        len: usize,
        width: i32,
        height: i32,
        sar: f64,
    }

    /// Returns 1 when a complete frame view has been written, otherwise 0.
    ///
    /// # Safety
    /// input must cover len valid bytes, out must be valid aligned writable
    /// storage for FrameView, and inputs must not alias the target. The caller
    /// must release owner once, and rgba remains valid until that release.
    #[no_mangle]
    pub unsafe extern "C" fn gf_thumbnail_decode(
        input: *const u8,
        len: usize,
        out: *mut FrameView,
    ) -> i32 {
        if out.is_null() {
            return 0;
        }
        out.write(FrameView {
            owner: ptr::null(),
            rgba: ptr::null(),
            len: 0,
            width: 0,
            height: 0,
            sar: 1.,
        });
        if input.is_null() || len > isize::MAX as usize {
            return 0;
        }
        let Ok(Some(frame)) = catch_unwind(|| {
            let bytes = slice::from_raw_parts(input, len);
            #[cfg(unix)]
            let path = {
                use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
                Path::new(OsStr::from_bytes(bytes))
            };
            // Qt supplies UTF-8 (as in the original path.toStdString()).
            // The native media shim opens Windows files with a wide path.
            #[cfg(windows)]
            let path = Path::new(std::str::from_utf8(bytes).ok()?);
            let desc = open(path).ok()?.at(0.).ok()?;
            let f = &desc.pixels;
            let width = i32::try_from(f.width).ok()?;
            let height = i32::try_from(f.height).ok()?;
            let capacity = f.width.checked_mul(f.height)?.checked_mul(4)?;
            if width < 1
                || height < 1
                || capacity != f.rgba.len()
                || !f.sar.is_finite()
                || f.sar <= 0.
            {
                return None;
            }
            let (rgba, len, sar) = (f.rgba.as_ptr(), f.rgba.len(), f.sar);
            let owner = Arc::into_raw(desc).cast::<c_void>();
            Some(FrameView {
                owner,
                rgba,
                len,
                width,
                height,
                sar,
            })
        }) else {
            return 0;
        };
        out.write(frame);
        1
    }
    /// # Safety
    /// Non-null owner must be one unfreed owner from gf_thumbnail_decode.
    #[no_mangle]
    pub unsafe extern "C" fn gf_thumbnail_release(owner: *const c_void) {
        if !owner.is_null() {
            drop(Arc::from_raw(owner.cast::<Picture<Frame>>()));
        }
    }
}
