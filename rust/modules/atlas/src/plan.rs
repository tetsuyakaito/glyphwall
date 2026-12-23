//! CPU-side renderer analysis plan. These values are passed to the original compute shader.
use super::strike_width;
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    pub w: i32,
    pub h: i32,
    pub sar: f64,
    pub rgba: &'a [u8],
}
impl Frame<'_> {
    pub fn validate(&self) -> Result<(), &'static str> {
        const ERR: &str = "Invalid RGBA source dimensions or aspect ratio";
        let ok = self.w > 0
            && self.h > 0
            && self.sar.is_finite()
            && self.sar > 0.
            && (self.w as usize)
                .checked_mul(self.h as usize)
                .and_then(|n| n.checked_mul(4))
                == Some(self.rgba.len());
        if ok {
            Ok(())
        } else {
            Err(ERR)
        }
    }
}
/// Scene cuts reset temporal history. The source sampling compares premultiplied
/// channels so invisible color differences do not reset the history.
pub fn scene_cut(a: Frame<'_>, b: Frame<'_>) -> Result<bool, &'static str> {
    a.validate()?;
    b.validate()?;
    if a.w != b.w || a.h != b.h || a.sar != b.sar {
        return Ok(true);
    }
    let (w, h) = (a.w as usize, a.h as usize);
    let mut sum = 0i64;
    for y in 0..18 {
        for x in 0..32 {
            let p = 4 * (((2 * y + 1) * h / 36) * w + (2 * x + 1) * w / 64);
            let alpha = i32::from(a.rgba[p + 3]);
            let beta = i32::from(b.rgba[p + 3]);
            for c in 0..3 {
                sum += i64::from(
                    (i32::from(a.rgba[p + c]) * alpha - i32::from(b.rgba[p + c]) * beta).abs(),
                );
            }
        }
    }
    Ok(sum > 32 * 18 * 3 * 255 * 30)
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AnalyzePlan {
    pub cols: i32,
    pub rows: i32,
    pub cw: i32,
    pub ch: i32,
    pub pad: i32,
    pub dispatch: [u32; 2],
    pub cell: [f32; 2],
    pub scale_uv: [f32; 2],
    pub lod: f32,
}
/// Renderer::analyze, after Renderer::upload has validated a frame.
pub fn analyze_plan(
    output: [i32; 2],
    cols: i32,
    src: [i32; 2],
    sar: f64,
    contain: bool,
    limit: i32,
) -> Result<AnalyzePlan, &'static str> {
    let [w, h] = output;
    let [fw, fh] = src;
    if w <= 0 || h <= 0 || cols <= 0 || cols > limit {
        return Err("Invalid grid width or output size");
    }
    let rows = (i64::from(h) * i64::from(cols) + 2 * i64::from(w) - 1) / (2 * i64::from(w));
    if rows > i64::from(limit) {
        return Err("Grid height exceeds OpenGL texture limit");
    }
    if fw <= 0 || fh <= 0 || sar <= 0. || !sar.is_finite() {
        return Err("Invalid RGBA source dimensions or aspect ratio");
    }
    let cw = strike_width(w, cols).unwrap();
    let ratio = f64::from(w) * f64::from(fh) / (f64::from(h) * f64::from(fw) * sar);
    let x = if contain {
        1f64.max(ratio)
    } else {
        1f64.min(ratio)
    };
    let y = x / ratio;
    let cell_h = 2. * f64::from(w) / (f64::from(h) * f64::from(cols));
    let footprint = (x * f64::from(fw) / f64::from(cols) / 4.).max(y * f64::from(fh) * cell_h / 8.);
    Ok(AnalyzePlan {
        cols,
        rows: rows as i32,
        cw,
        ch: 2 * cw,
        pad: 2,
        dispatch: [(cols as u32).div_ceil(8), (rows as u32).div_ceil(8)],
        cell: [1. / cols as f32, cell_h as f32],
        scale_uv: [x as f32, y as f32],
        lod: footprint.log2().max(0.) as f32,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upload_checks() {
        let rgba = [0, 0, 0, 255];
        let ok = Frame {
            w: 1,
            h: 1,
            sar: 1.,
            rgba: &rgba,
        };
        assert!(ok.validate().is_ok());
        for frame in [
            Frame { w: 0, ..ok },
            Frame { h: 0, ..ok },
            Frame { sar: 0., ..ok },
            Frame {
                sar: f64::NAN,
                ..ok
            },
            Frame {
                sar: f64::INFINITY,
                ..ok
            },
            Frame {
                rgba: &rgba[..3],
                ..ok
            },
        ] {
            assert_eq!(
                frame.validate(),
                Err("Invalid RGBA source dimensions or aspect ratio")
            );
        }
    }
    #[test]
    fn dimensions_change_cut() {
        let a = Frame {
            w: 1,
            h: 2,
            sar: 1.,
            rgba: &[0; 8],
        };
        let b = Frame { w: 2, h: 1, ..a };
        assert_eq!(scene_cut(a, b), Ok(true));
    }
}
