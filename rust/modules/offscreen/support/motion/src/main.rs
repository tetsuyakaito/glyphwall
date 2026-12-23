use glyphwall_motion_recovery::{columns, stage, Effect, Settings};
fn main() {
    for duration_ms in [0, 170, 5000, 59999] {
        for width in [640, 1920, 3840] {
            for cols in [0, 8, 90, 200, 1024] {
                for start_cols in [8, 80, 210] {
                    for effect in [Effect::Fall, Effect::Wipe, Effect::None] {
                        let s = Settings {
                            effect,
                            duration_ms,
                            start_cols,
                            cols,
                            max_cols: 200,
                        };
                        for i in -2..=34 {
                            let x =
                                stage(f64::from(i) * f64::from(duration_ms) / 32_000.0, &s, width);
                            println!(
                                "S {} {} {:08x} {:016x} {}",
                                x.a,
                                x.b,
                                x.mix.to_bits(),
                                x.t.to_bits(),
                                x.phase
                            );
                        }
                    }
                }
            }
        }
    }
    for count in [1, 8, 90, 320, 1024] {
        for seed in [0, 42, 2147483647] {
            for i in -2..=22 {
                for [a, b, c, d] in columns(count, seed, f64::from(i) / 20.) {
                    println!(
                        "C {:08x} {:08x} {:08x} {:08x}",
                        a.to_bits(),
                        b.to_bits(),
                        c.to_bits(),
                        d.to_bits()
                    );
                }
            }
        }
    }
}
