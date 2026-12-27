// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_media_postprocess::Frame;

#[test]
fn display_matrices_preserve_pixels_and_reuse_storage() {
    for (w, h) in [(1, 1), (1, 5), (3, 2), (4, 4), (5, 5), (16, 9)] {
        for (a, b, c, d) in [
            (1i32, 0i32, 0i32, 1i32),
            (-1, 0, 0, 1),
            (1, 0, 0, -1),
            (-1, 0, 0, -1),
            (0, 1, 1, 0),
            (0, -1, 1, 0),
            (0, 1, -1, 0),
            (0, -1, -1, 0),
        ] {
            let mut matrix = [0u8; 36];
            for (i, v) in [(0, a), (1, b), (3, c), (4, d)] {
                matrix[4 * i..4 * i + 4].copy_from_slice(&(v << 16).to_ne_bytes());
            }
            let pixels: Vec<_> = (0..w * h).flat_map(|i| [i as u8, 21, 37, 255]).collect();
            let mut f = Frame {
                width: w,
                height: h,
                sar: 2.0,
                rgba: pixels.clone(),
            };
            let ptr = f.rgba.as_ptr();
            f.postprocess(false, Some(&matrix), None).unwrap();
            let (ow, oh, sar) = if b == 0 { (w, h, 2.0) } else { (h, w, 0.5) };
            assert_eq!((f.width, f.height, f.sar), (ow, oh, sar));
            if b == 0 || w == h {
                assert_eq!(ptr, f.rgba.as_ptr());
            }
            for y in 0..h {
                for x in 0..w {
                    let axis = |u: i32, v: i32, n: usize| {
                        let pos = u * x as i32 + v * y as i32;
                        if u + v < 0 {
                            (n as i32 - 1 + pos) as usize
                        } else {
                            pos as usize
                        }
                    };
                    let dst = 4 * (axis(a, c, ow) + ow * axis(b, d, oh));
                    let src = 4 * (x + w * y);
                    assert_eq!(f.rgba[dst..dst + 4], pixels[src..src + 4]);
                }
            }
        }
    }
}
