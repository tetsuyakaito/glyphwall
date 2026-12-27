// Minimal prefixes of FreeType's public C records (validated by the ABI probe).
// No FreeType object is constructed in Rust. Only the fields needed below are read;
// the library allocates/frees the full records. C long varies between LP64 and LLP64.
use std::ffi::{c_int, c_long, c_uint, c_ulong, c_void};
use std::ptr;

#[repr(C)]
struct Generic {
    data: *mut c_void,
    finalizer: Option<unsafe extern "C" fn(*mut c_void)>,
}
#[repr(C)]
pub(crate) struct Bitmap {
    rows: c_uint,
    width: c_uint,
    pitch: c_int,
    buffer: *mut u8,
    _num_grays: u16,
    _pixel_mode: u8,
    _palette_mode: u8,
    _palette: *mut c_void,
}
#[repr(C)]
pub(crate) struct Slot {
    _library: *mut c_void,
    _face: *mut c_void,
    _next: *mut c_void,
    _index: c_uint,
    _generic: Generic,
    _metrics: [c_long; 8],
    _linear: [c_long; 2],
    _advance: [c_long; 2],
    _format: c_uint,
    bitmap: Bitmap,
    left: c_int,
    top: c_int,
}
#[repr(C)]
pub(crate) struct Face {
    _num_faces: c_long,
    _index: c_long,
    flags: c_long,
    _style: c_long,
    _num_glyphs: c_long,
    _family: *mut i8,
    _style_name: *mut i8,
    _num_sizes: c_int,
    _sizes: *mut c_void,
    _num_charmaps: c_int,
    _charmaps: *mut c_void,
    _generic: Generic,
    _bbox: [c_long; 4],
    em: u16,
    _asc: i16,
    _desc: i16,
    _height: i16,
    max_advance: i16,
    _max_h: i16,
    _underline: i16,
    _thickness: i16,
    glyph: *mut Slot,
}
#[link(name = "freetype")]
extern "C" {
    fn FT_Init_FreeType(lib: *mut *mut c_void) -> c_int;
    fn FT_Done_FreeType(lib: *mut c_void) -> c_int;
    fn FT_New_Memory_Face(
        lib: *mut c_void,
        bytes: *const u8,
        len: c_long,
        idx: c_long,
        face: *mut *mut Face,
    ) -> c_int;
    fn FT_Done_Face(face: *mut Face) -> c_int;
    fn FT_Set_Char_Size(face: *mut Face, w: c_long, h: c_long, dx: c_uint, dy: c_uint) -> c_int;
    fn FT_Get_Char_Index(face: *mut Face, code: c_ulong) -> c_uint;
    fn FT_Load_Glyph(face: *mut Face, index: c_uint, flags: i32) -> c_int;
    fn FT_Render_Glyph(slot: *mut Slot, mode: c_uint) -> c_int;
}
fn check(code: c_int, what: &str) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("{what} failed, FreeType error {code}"))
    }
}
struct Library(*mut c_void);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            FT_Done_FreeType(self.0);
        }
    }
}
struct OwnedFace(*mut Face);
impl Drop for OwnedFace {
    fn drop(&mut self) {
        unsafe {
            FT_Done_Face(self.0);
        }
    }
}

pub(crate) fn draw(data: &[u8], name: &str, w: usize, a: &mut crate::Atlas, mut sink: Option<&mut crate::BandSink<'_>>) -> Result<(), String> {
    // Buffer outlives the face; face is destroyed before library, including on error.
    let mut lib = ptr::null_mut();
    unsafe {
        check(FT_Init_FreeType(&mut lib), "FreeType initialization")?;
        let lib = Library(lib);
        let mut face = ptr::null_mut();
        if data.is_empty()
            || c_long::try_from(data.len()).is_err()
            || FT_New_Memory_Face(lib.0, data.as_ptr(), data.len() as c_long, 0, &mut face) != 0
        {
            return Err(format!("Cannot open font {name}"));
        }
        let face = OwnedFace(face);
        if (*face.0).flags & 5 != 5 {
            return Err("Expected a scalable monospace font".into());
        }
        let em =
            (64.0 * w as f64 * f64::from((*face.0).em) / f64::from((*face.0).max_advance)).round();
        check(
            FT_Set_Char_Size(face.0, 0, em as c_long, 72, 72),
            "Font sizing",
        )?;
        let (h, pad) = (a.ch, a.pad);
        let pitch = w + 2 * pad;
        let line = h + 2 * pad;
        let stride = 16 * pitch;
        for k in 0..95 {
            let idx = FT_Get_Char_Index(face.0, (k + 32) as c_ulong);
            if idx == 0 {
                return Err("Missing printable ASCII glyph".into());
            }
            check(FT_Load_Glyph(face.0, idx, 2 | 8), "Glyph loading")?;
            let slot = (*face.0).glyph;
            check(FT_Render_Glyph(slot, 0), "Glyph rasterization")?;
            let b = &(*slot).bitmap;
            let row = if sink.is_some() { 0 } else { k / 16 };
            let base = (line * row + pad) * stride + pitch * (k % 16) + pad;
            let y0 = (0.72 * h as f64).round() as i64 - i64::from((*slot).top);
            for y in 0..b.rows {
                let dest_y = y0 + i64::from(y);
                if !(0..h as i64).contains(&dest_y) {
                    continue;
                }
                for x in 0..b.width {
                    let dest_x = i64::from(x) + i64::from((*slot).left);
                    if (0..w as i64).contains(&dest_x) {
                        // The rasterizer owns b.buffer. FreeType defines pitch as the signed
                        // offset to move one row down; the glyph is loaded before this loop.
                        let off = i64::from(y) * i64::from(b.pitch) + i64::from(x);
                        a.pixels[base + dest_y as usize * stride + dest_x as usize] =
                            *b.buffer.offset(off as isize);
                    }
                }
            }
            a.glyphs[k] = crate::measure(&a.pixels[base..], stride, w, h);
            if k % 16 == 15 || k == 94 {
                if let Some(emit) = sink.as_mut() {
                    emit((k / 16) * line, stride, line, &a.pixels)?;
                    if k != 94 { a.pixels.fill(0); }
                }
            }
        }
    }
    Ok(())
}
// Integration probe compares these Rust offsets to the actual C headers (not constants).
#[doc(hidden)]
pub fn abi_probe() -> [usize; 12] {
    use std::mem::offset_of;
    [
        offset_of!(Face, flags),
        offset_of!(Face, em),
        offset_of!(Face, max_advance),
        offset_of!(Face, glyph),
        offset_of!(Slot, bitmap),
        offset_of!(Slot, left),
        offset_of!(Slot, top),
        offset_of!(Bitmap, rows),
        offset_of!(Bitmap, width),
        offset_of!(Bitmap, pitch),
        offset_of!(Bitmap, buffer),
        std::mem::size_of::<Bitmap>(),
    ]
}
