//! CPU transition logic from the pinned Glyphwall C++ baseline.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Fall,
    Wipe,
    None,
}
pub struct Settings {
    pub effect: Effect,
    pub duration_ms: i32,
    pub start_cols: i32,
    pub cols: i32,
    pub max_cols: i32,
}
pub struct Stage {
    pub a: i32,
    pub b: i32,
    pub mix: f32,
    pub t: f64,
    pub phase: &'static str,
}
pub fn stage(elapsed: f64, s: &Settings, width: i32) -> Stage {
    let target = if s.cols > 0 {
        s.cols
    } else {
        s.max_cols.min(80.max((width + 3) / 6))
    };
    let start = s.start_cols.clamp(1, target);
    let mut t = if s.effect == Effect::None || s.duration_ms <= 0 {
        2.8
    } else {
        (elapsed * 2800.0 / f64::from(s.duration_ms)).clamp(0.0, 2.8)
    };
    for cut in [1.25, 1.55, 2.7, 2.8] {
        if (t - cut).abs() < 1e-12 {
            t = cut;
        }
    }
    let fixed = |a, phase| Stage {
        a,
        b: a,
        mix: 0.0,
        t,
        phase,
    };
    if t >= 2.7 {
        return fixed(target, if t >= 2.8 { "steady" } else { "resolved" });
    }
    if t < 1.25 {
        return fixed(
            start,
            if s.effect == Effect::Wipe {
                "wipe"
            } else {
                "fall"
            },
        );
    }
    if t <= 1.55 || start == target {
        return fixed(start, "hold");
    }
    let u = (t - 1.55) / 1.15;
    let lower = f64::from(start).ln();
    let upper = f64::from(target).ln();
    let weight = u * u * (3.0 - 2.0 * u);
    let log_width = (lower + weight * (upper - lower)).min(upper);
    let (mut a, mut b) = (start, target);
    let mut base = 5i64;
    while base < i64::from(target) {
        for n in [base, 3 * base / 2] {
            let x = n as f64;
            if x < f64::from(start) * 1.125 || x > f64::from(target) / 1.125 {
                continue;
            }
            if x.ln() <= log_width {
                a = n as i32;
            } else {
                b = b.min(n as i32);
            }
        }
        base *= 2;
    }
    let mix = ((log_width - f64::from(a).ln()) / (f64::from(b) / f64::from(a)).ln()).clamp(0.0, 1.0)
        as f32;
    Stage {
        a,
        b,
        mix,
        t,
        phase: "refine",
    }
}
fn scramble(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
pub fn columns(count: usize, seed: u32, time: f64) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(count);
    columns_into(&mut out, count, seed, time);
    out
}
/// Fill reusable transition-column storage without allocating when capacity is sufficient.
pub fn columns_into(out: &mut Vec<[f32; 4]>, count: usize, seed: u32, time: f64) {
    out.clear();
    out.reserve_exact(count);
    while out.len() < count {
        let key = scramble(seed ^ (out.len() as u32));
        let n = |ch: u32| {
            f64::from(scramble(key.wrapping_add(ch.wrapping_mul(0x9e3779b9))) >> 8) / 16777216.0
        };
        let span = if n(0) < 0.79 {
            1 + (3.0 * n(1)) as usize
        } else {
            4 + (6.0 * n(1)) as usize
        };
        let width = ((span * count + 160) / 320).max(1).min(count - out.len());
        let (delay, travel, trail) = (0.22 * n(2), 0.68 + 0.30 * n(3), 0.04 + 0.19 * n(4));
        let displacement = |t: f64| {
            let u = ((t - delay) / travel).clamp(0.0, 1.0);
            ((1.0 + trail) * u * (0.18 + 0.82 * u)) as f32
        };
        let (y, prev, lag) = (
            displacement(time),
            displacement(time - 0.1),
            (0.32 + 0.40 * n(5)) as f32,
        );
        for j in 0..width {
            let variation = (n(6 + j as u32) - 0.5) as f32;
            let edge = (trail as f32) * (1.0 + 0.12 * variation);
            out.push([y, (trail as f32).min(edge), prev, lag + 0.19 * variation]);
        }
    }
}
