// SPDX-License-Identifier: GPL-3.0-or-later
//! Native directory scan, ordered media results, and thumbnail planning.
#![cfg(unix)]
use std::{
    ffi::c_void,
    fs,
    os::unix::ffi::OsStrExt,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    ptr, slice,
};
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    // Qt sorts directories using its QString case-insensitive order.
    pub folders: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
    pub read_error: bool,
}
pub fn scan(path: &Path, browse: bool, mut canceled: impl FnMut() -> bool) -> Scan {
    let mut result = Scan::default();
    let Ok(entries) = fs::read_dir(path) else {
        result.read_error = true;
        return result;
    };
    let mut sorted = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            result.read_error = true;
            return result;
        };
        if canceled() {
            return Scan::default();
        }
        let name = entry.file_name();
        let name = Path::new(&name);
        let ext = name
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase);
        let media = ext
            .as_deref()
            .is_some_and(|e| matches!(e, "mp4" | "webm" | "mkv" | "png" | "jpg" | "jpeg" | "webp"));
        if !browse && !media {
            continue;
        }
        let p = entry.path();
        let Ok(metadata) = fs::metadata(&p) else {
            continue;
        };
        if browse && metadata.is_dir() {
            if !name.as_os_str().as_bytes().starts_with(b".") {
                result.folders.push(p);
            }
        } else if media && metadata.is_file() {
            sorted.push(p);
        }
    }
    // All candidates share a parent, so the native path order is the raw POSIX
    // byte order of the filename component (before converting to QString).
    sorted.sort_unstable_by(|a, b| a.as_os_str().as_bytes().cmp(b.as_os_str().as_bytes()));
    for file in sorted {
        if canceled() {
            return Scan::default();
        }
        result.files.push(file);
    }
    result
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Viewport {
    pub first: i32,
    pub last: i32,
}
pub fn viewport(first: i32, last: i32, row_count: i32) -> Viewport {
    let first = first.clamp(0, row_count.max(0));
    Viewport {
        first,
        last: last.min(first.saturating_add(63)),
    }
}
pub fn next_thumbnail(
    directories: i32,
    v: Viewport,
    count: i32,
    decoding: bool,
    mut cached: impl FnMut(i32) -> bool,
) -> Option<i32> {
    if decoding {
        return None;
    }
    (directories.max(v.first).max(0)..count.max(0))
        .take_while(|row| *row <= v.last)
        .find(|row| !cached(*row))
}
pub fn crop(w: i32, h: i32, sar: f64) -> [f64; 4] {
    fn min(a: f64, b: f64) -> f64 {
        if b < a {
            b
        } else {
            a
        }
    }
    let (w, h) = (f64::from(w), f64::from(h));
    let cw = min(w, 2. * h / sar);
    let ch = min(h, w * sar / 2.);
    [(w - cw) / 2., (h - ch) / 2., cw, ch]
}
fn encode(scan: Scan) -> Vec<u8> {
    let mut bytes = vec![u8::from(scan.read_error)];
    for category in [scan.folders, scan.files] {
        bytes.extend_from_slice(&(category.len() as u64).to_le_bytes());
        for path in category {
            // std::filesystem::path::generic_u8string collapses POSIX slash runs.
            // Do not change component spelling, "." or ".." in this conversion.
            let mut raw = path.as_os_str().as_bytes().to_vec();
            raw.dedup_by(|b, a| *b == b'/' && *a == b'/');
            bytes.extend_from_slice(&(raw.len() as u64).to_le_bytes());
            bytes.extend_from_slice(&raw);
        }
    }
    bytes
}
type Cancelled = unsafe extern "C" fn(*mut c_void) -> i32;
type IsCached = unsafe extern "C" fn(*mut c_void, i32) -> i32;

/// # Safety
/// Input covers length valid bytes; out_len is writable and non-overlapping.
/// Callback may not unwind and ctx must stay valid. Release output with scan_free.
#[no_mangle]
pub unsafe extern "C" fn gf_library_scan(
    input: *const u8,
    length: usize,
    browse: i32,
    callback: Option<Cancelled>,
    ctx: *mut c_void,
    out_len: *mut usize,
) -> *mut u8 {
    if out_len.is_null() {
        return ptr::null_mut();
    }
    *out_len = 0;
    if input.is_null() || length > isize::MAX as usize {
        return ptr::null_mut();
    }
    let Some(callback) = callback else {
        return ptr::null_mut();
    };
    let Ok(result) = catch_unwind(AssertUnwindSafe(|| {
        let path = Path::new(std::ffi::OsStr::from_bytes(slice::from_raw_parts(
            input, length,
        )));
        encode(scan(path, browse != 0, || callback(ctx) != 0))
    })) else {
        return ptr::null_mut();
    };
    let bytes = result.into_boxed_slice();
    *out_len = bytes.len();
    Box::into_raw(bytes).cast::<u8>()
}
/// # Safety
/// Non-null ptr/len must be a matching unfreed result from gf_library_scan.
#[no_mangle]
pub unsafe extern "C" fn gf_library_scan_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr::slice_from_raw_parts_mut(ptr, len)));
    }
}
/// # Safety
/// first and last are valid, non-overlapping output pointers.
#[no_mangle]
pub unsafe extern "C" fn gf_library_viewport(first: *mut i32, last: *mut i32, rows: i32) {
    if first.is_null() || last.is_null() {
        return;
    }
    let v = viewport(*first, *last, rows);
    *first = v.first;
    *last = v.last;
}
/// # Safety
/// Callback may not unwind; ctx stays valid for this call.
#[no_mangle]
pub unsafe extern "C" fn gf_library_next(
    directories: i32,
    first: i32,
    last: i32,
    rows: i32,
    decoding: i32,
    cached: Option<IsCached>,
    ctx: *mut c_void,
) -> i32 {
    let Some(cached) = cached else {
        return -1;
    };
    next_thumbnail(
        directories,
        Viewport { first, last },
        rows,
        decoding != 0,
        |row| cached(ctx, row) != 0,
    )
    .unwrap_or(-1)
}
/// # Safety
/// out points to space for four writable f64 values.
#[no_mangle]
pub unsafe extern "C" fn gf_library_crop(w: i32, h: i32, sar: f64, out: *mut f64) {
    if !out.is_null() {
        let values = crop(w, h, sar);
        values.as_ptr().copy_to_nonoverlapping(out, values.len());
    }
}
