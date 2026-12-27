//! Rust preparation of Glyphfall's CPU atlas pixels and std140 typeface table.
//! Glyphfall C++ baseline: 0f116dcf5f874911bbeea8f7b94891472deda453.
mod ft;
#[doc(hidden)]
pub use ft::abi_probe;
use std::{fs, path::Path};

#[derive(Default, Clone, Copy, Debug)]
pub struct Glyph {
    pub ink: f32,
    pub cx: f32,
    pub cy: f32,
    pub mask: [f32; 16],
}
pub struct Atlas {
    pub cw: usize,
    pub ch: usize,
    pub pad: usize,
    pub pixels: Vec<u8>,
    pub glyphs: [Glyph; 95],
}
fn measure(p: &[u8], stride: usize, w: usize, h: usize) -> Glyph {
    let mut g = Glyph::default();
    for y in 0..h {
        for x in 0..w {
            let ink = p[y * stride + x] as f32 / 255.;
            if ink == 0. {
                continue;
            }
            g.ink += ink;
            g.cx += ink * (x as f32 + 0.5);
            g.cy += ink * (y as f32 + 0.5);
            for i in 4 * y / h..=(4 * y + 3) / h {
                let dy = (4 * y + 4).min((i + 1) * h) - (4 * y).max(i * h);
                for j in 4 * x / w..=(4 * x + 3) / w {
                    let dx = (4 * x + 4).min((j + 1) * w) - (4 * x).max(j * w);
                    g.mask[4 * i + j] += ink * (dx * dy) as f32 / (w * h) as f32;
                }
            }
        }
    }
    if g.ink != 0. {
        g.cx /= w as f32 * g.ink;
        g.cy /= h as f32 * g.ink;
    } else {
        g.cx = 0.5;
        g.cy = 0.5;
    }
    g.ink /= (w * h) as f32;
    g
}

pub fn make_atlas(font: &Path, cell_width: i32) -> Result<Atlas, String> {
    build_atlas(font, cell_width, None)
}

/// Uploads six horizontal bands in order. The callback receives the vertical
/// offset, atlas width, band height and tightly packed R8 bytes; its borrow
/// expires on return, before this same scratch storage is reused.
pub fn make_atlas_bands(
    font: &Path, cell_width: i32,
    mut band: impl FnMut(usize, usize, usize, &[u8]) -> Result<(), String>,
) -> Result<[Glyph; 95], String> {
    Ok(build_atlas(font, cell_width, Some(&mut band))?.glyphs)
}
type BandSink<'a> = dyn FnMut(usize, usize, usize, &[u8]) -> Result<(), String> + 'a;

fn build_atlas(font: &Path, cell_width: i32, sink: Option<&mut BandSink<'_>>) -> Result<Atlas, String> {
    if !(1..=512).contains(&cell_width) {
        return Err("Unsupported atlas cell width".into());
    }
    let w = cell_width as usize;
    let h = 2 * w;
    let pad = 2;
    let data = fs::read(font).map_err(|_| format!("Cannot open font {}", font.display()))?;
    let mut a = Atlas {
        cw: w,
        ch: h,
        pad,
        pixels: vec![0; 16 * (w + 2 * pad) * (h + 2 * pad) * if sink.is_some() { 1 } else { 6 }],
        glyphs: [Glyph::default(); 95],
    };
    ft::draw(&data, &font.display().to_string(), w, &mut a, sink)?;
    Ok(a)
}
#[repr(C)]
pub struct Typeface {
    pub metric: [[f32; 4]; 95],
    pub shape: [[f32; 16]; 95],
    pub lookup: [[u32; 4]; 256],
}
impl Typeface {
    pub fn new(atlas: &Atlas) -> Self {
        Self::from_glyphs(&atlas.glyphs)
    }
    pub fn from_glyphs(g: &[Glyph; 95]) -> Self {
        let mut order: Vec<_> = (0..95).collect();
        order.sort_by(|&a, &b| {
            g[a].ink
                .partial_cmp(&g[b].ink)
                .expect("finite measured ink")
        });
        let mut t = Self {
            metric: [[0.; 4]; 95],
            shape: [[0.; 16]; 95],
            lookup: [[0; 4]; 256],
        };
        for i in 0..95 {
            t.metric[i] = [g[i].ink / g[order[94]].ink, g[i].cx, g[i].cy, 0.];
            let mut norm = 0.;
            for j in 0..16 {
                let d = g[i].mask[j] - g[i].ink;
                t.shape[i][j] = d;
                norm += d * d;
            }
            if norm > 0. {
                let mag = f32::sqrt(norm);
                for d in &mut t.shape[i] {
                    *d /= mag;
                }
            }
            t.lookup[i][0] = order[i] as u32;
        }
        let mut rank = 1;
        for i in 0..256 {
            while rank < 94
                && (2 * i) as f32 / 255. > t.metric[order[rank]][0] + t.metric[order[rank + 1]][0]
            {
                rank += 1;
            }
            t.lookup[i][1] = rank as u32;
        }
        t
    }
}
/// For validated positive output width and column count.
pub fn strike_width(w: i32, cols: i32) -> Option<i32> {
    if w < 1 || cols < 1 {
        return None;
    }
    let cw = 5.max(((w as i64 + cols as i64 - 1) / cols as i64) as i32);
    Some(match cw {
        0..=32 => cw,
        33..=40 => 40,
        41..=48 => 48,
        49..=64 => 64,
        65..=80 => 80,
        _ => 96,
    })
}
pub mod plan;
