use glyphfall_atlas::plan::{analyze_plan, scene_cut, Frame};
use std::io::{self, BufRead};
fn main() {
    for line in io::stdin().lock().lines() {
        let l = line.unwrap();
        let mut fields = l.split_ascii_whitespace();
        let op = fields.next().unwrap();
        let v: Vec<i32> = fields.map(|s| s.parse().unwrap()).collect();
        if op == "P" {
            let plan = analyze_plan(
                [v[0], v[1]],
                v[2],
                [v[3], v[4]],
                f64::from(v[5]) / f64::from(v[6]),
                v[7] != 0,
                v[8],
            );
            match plan {
                Ok(p) => println!(
                    "ok {} {} {} {} {} {} {} {} {} {} {} {}",
                    p.cols,
                    p.rows,
                    p.cw,
                    p.ch,
                    p.pad,
                    p.dispatch[0],
                    p.dispatch[1],
                    p.cell[0].to_bits(),
                    p.cell[1].to_bits(),
                    p.scale_uv[0].to_bits(),
                    p.scale_uv[1].to_bits(),
                    p.lod.to_bits()
                ),
                Err(s) => println!("{s}"),
            }
        } else {
            let (w, h) = (v[0], v[1]);
            let n = w as usize * h as usize * 4;
            let mut a = vec![0u8; n];
            let mut b = vec![0u8; n];
            let mut rng = v[2] as u32;
            let mode = v[3];
            let delta = v[4];
            let an = |channel| if channel == 3 { 255 } else { 0 };
            for i in 0..n {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                let r = (rng >> 24) as u8;
                (a[i], b[i]) = match mode {
                    0 => (r, r),
                    1 => (r, (i32::from(r) + delta).clamp(0, 255) as u8),
                    2 => (an(i % 4), if i % 4 == 3 { 255 } else { delta as u8 }),
                    3 => (
                        if i % 4 == 3 { 0 } else { r },
                        if i % 4 == 3 { 0 } else { r ^ 255 },
                    ),
                    _ => (
                        r,
                        if i % 4 == 3 {
                            r.wrapping_add(delta as u8)
                        } else {
                            r ^ 255
                        },
                    ),
                };
            }
            let f1 = Frame {
                w,
                h,
                sar: 1.,
                rgba: &a,
            };
            let f2 = Frame {
                w,
                h,
                sar: if v[5] == 0 { 1. } else { 2. },
                rgba: &b,
            };
            println!("{}", u8::from(scene_cut(f1, f2).unwrap()));
        }
    }
}
