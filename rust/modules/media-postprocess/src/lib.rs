// SPDX-License-Identifier: GPL-3.0-or-later
//! Pixel post-processing after FFmpeg has converted a decoded frame to top-down RGBA8.
//! Container probing, timestamp calculation, color conversion and decoder ownership are external.

#[derive(Clone, Debug)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub sar: f64,
    pub rgba: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameError {
    InvalidDimensions,
    InvalidRgbaLength,
    NonOrthogonal,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidDimensions => "Invalid decoded frame dimensions",
            Self::InvalidRgbaLength => "Invalid decoded RGBA frame length",
            Self::NonOrthogonal => "Unsupported non-orthogonal display matrix",
        })
    }
}

impl std::error::Error for FrameError {}

impl Frame {
    fn validate(&self) -> Result<(), FrameError> {
        if self.width == 0 || self.height == 0 { return Err(FrameError::InvalidDimensions); }
        let wanted = self.width.checked_mul(self.height)
            .and_then(|p| p.checked_mul(4)).ok_or(FrameError::InvalidDimensions)?;
        if wanted != self.rgba.len() { return Err(FrameError::InvalidRgbaLength); }
        Ok(())
    }

    /// Prefer a complete per-frame matrix to the stream's coded matrix. A too-short
    /// per-frame entry falls back; an invalid but complete matrix is an error.
    /// The 9 i32 display-matrix coefficients are native-endian FFmpeg side data.
    pub fn postprocess(
        &mut self, premultiplied: bool, frame_side: Option<&[u8]>, coded_side: Option<&[u8]>,
    ) -> Result<(), FrameError> {
        self.validate()?;
        if premultiplied {
            for pixel in self.rgba.chunks_exact_mut(4) {
                let alpha = u32::from(pixel[3]);
                if alpha == 0 || alpha == 255 { continue; }
                for c in &mut pixel[..3] {
                    *c = ((255 * u32::from(*c) + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        let matrix = frame_side.filter(|s| s.len() >= 36)
            .or_else(|| coded_side.filter(|s| s.len() >= 36));
        let Some(m) = matrix else { return Ok(()) };
        let axis = |index: usize| {
            i32::from_ne_bytes(m[4*index..4*index+4].try_into().unwrap()).signum()
        };
        let (a,b,c,d) = (axis(0), axis(1), axis(3), axis(4));
        if (a,b,c,d) == (1,0,0,1) { return Ok(()); }
        if a*a+b*b != 1 || c*c+d*d != 1 || a*c+b*d != 0 {
            return Err(FrameError::NonOrthogonal);
        }
        let (w,h) = (self.width,self.height);
        // Whole-pixel permutations: keep the Rust-owned conversion buffer allocation
        // (including its tail padding capacity). Do not reinterpret byte alignment.
        if b == 0 || w == h {
            let (pixels, tail) = self.rgba.as_chunks_mut::<4>();
            debug_assert!(tail.is_empty());
            if b != 0 {
                // Square transpose followed by output-axis mirrors. Non-square
                // axis swaps retain the existing contiguous scratch-buffer path.
                for y in 0..h {
                    for x in 0..y {
                        pixels.swap(y * w + x, x * w + y);
                    }
                }
            }
            let flip_x = if b == 0 { a < 0 } else { c < 0 };
            let flip_y = if b == 0 { d < 0 } else { b < 0 };
            match (flip_x, flip_y) {
                (true, true) => pixels.reverse(),
                (true, false) => pixels.chunks_exact_mut(w).for_each(|row| row.reverse()),
                (false, true) => {
                    let (top, rest) = pixels.split_at_mut((h / 2) * w);
                    for (t, u) in top.chunks_exact_mut(w).zip(rest.rchunks_exact_mut(w)) {
                        t.swap_with_slice(u);
                    }
                }
                (false, false) => {}
            }
            if b != 0 { self.sar = 1.0 / self.sar; }
            return Ok(());
        }
        let (ow,oh) = if b == 0 { (w,h) } else { (h,w) };
        let mut dst = vec![0; self.rgba.len()];
        for y in 0..h {
            for x in 0..w {
                // The orthogonality check guarantees one signed unit vector per axis.
                let ox = if a > 0 { x } else if a < 0 { ow - 1 - x }
                    else if c > 0 { y } else { ow - 1 - y };
                let oy = if b > 0 { x } else if b < 0 { oh - 1 - x }
                    else if d > 0 { y } else { oh - 1 - y };
                let from = 4 * (x + w*y);
                let to = 4 * (ox + ow*oy);
                dst[to..to+4].copy_from_slice(&self.rgba[from..from+4]);
            }
        }
        self.width = ow;
        self.height = oh;
        if b != 0 { self.sar = 1.0 / self.sar; }
        self.rgba = dst;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn malformed_frames_return_errors() {
        let mut f = Frame {width:0, height:2, sar:1., rgba:vec![]};
        assert_eq!(f.postprocess(false,None,None),Err(FrameError::InvalidDimensions));
        f.width = usize::MAX;
        assert_eq!(f.postprocess(false,None,None),Err(FrameError::InvalidDimensions));
        f.width=1;
        assert_eq!(f.postprocess(false,None,None),Err(FrameError::InvalidRgbaLength));
    }
    #[test] fn untouched_alpha_endpoints() {
        let mut f=Frame{width:2,height:1,sar:1.,rgba:vec![1,6,8,0,1,6,8,255]};
        let expected=f.rgba.clone(); f.postprocess(true,None,None).unwrap();
        assert_eq!(f.rgba,expected);
    }
}
