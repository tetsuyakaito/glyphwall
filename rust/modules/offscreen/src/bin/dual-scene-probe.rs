use glyphfall_offscreen::{
    gl::Offscreen,
    scene::{Effect, Frame, Picture, Scene, ScenePool, Settings, Size},
};
use std::{
    collections::HashMap,
    fs,
    io::{self, BufRead},
    path::PathBuf,
    rc::Rc,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or("root")?);
    let dir = PathBuf::from(args.next().ok_or("dir")?);
    let ctx = Offscreen::new()?;
    println!("{}\n{}", ctx.version(), ctx.renderer());
    let pool = ScenePool::new(&ctx, &root);
    let mut scenes: HashMap<i32, Scene<'_>> = HashMap::new();
    let mut active = 0;
    let mut pictures: HashMap<i32, Picture> = HashMap::new();
    let mut index = 0;
    for l in io::stdin().lock().lines() {
        let l = l?;
        let mut fields = l.split_ascii_whitespace();
        let op = fields.next().ok_or("op")?;
        let v: Vec<i32> = fields.map(|s| s.parse()).collect::<Result<_, _>>()?;
        match op {
            "P" => {
                let [id, w, h, num, den, seed, pattern]: [i32; 7] =
                    v.try_into().map_err(|_| "picture fields")?;
                let mut rng = seed as u32;
                let mut rgba = Vec::new();
                for y in 0..h {
                    for x in 0..w {
                        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                        let shift = (rng >> 27) as i32;
                        let (r, g, b, a) = match pattern {
                            0 => (x * 7 + y * 2, y * 9 + x * 3, (x ^ y) * 4, 255),
                            1 => (
                                255 - ((x * 3 + y * 4) & 255),
                                x * 9 + shift,
                                (y * 11) ^ shift,
                                (x * 7 + y * 5) & 255,
                            ),
                            2 => (
                                (x * 7 + y * 2) + 3,
                                (y * 9 + x * 3) + 1,
                                ((x ^ y) * 4) + 2,
                                255,
                            ),
                            3 => (
                                x * 5,
                                y * 8,
                                (x + y) * 9,
                                if (x + y) % 3 == 0 { 0 } else { 128 },
                            ),
                            _ => (x * 3 + y * 7, y * 3 + x * 9, rng as i32, shift * 8),
                        };
                        rgba.extend([r as u8, g as u8, b as u8, a as u8]);
                    }
                }
                pictures.insert(
                    id,
                    Rc::new(Frame::from_owned(w, h, f64::from(num) / f64::from(den), rgba)),
                );
            }
            "S" => {
                active = v[0];
                scenes.insert(active, Scene::new_with_pool(&pool, Size { w: v[1], h: v[2] })?);
            }
            "O" => { active = v[0]; }
            "X" => { scenes.remove(&v[0]).ok_or("scene")?; }
            "H" => {
                let s = Settings {
                    effect: match v[1] {
                        0 => Effect::Fall,
                        1 => Effect::Wipe,
                        _ => Effect::None,
                    },
                    duration_ms: v[2],
                    start_cols: v[3],
                    cols: v[4],
                    max_cols: v[5],
                    seed: v[6] as u32,
                    rtl: v[7] & 1 != 0,
                    mono: v[7] & 2 != 0,
                    contain: v[7] & 4 != 0,
                    spaces: v[7] & 8 != 0,
                };
                scenes
                    .get_mut(&active)
                    .ok_or("scene")?
                    .handoff(pictures[&v[0]].clone(), s)?;
            }
            "D" => {
                let s = scenes.get_mut(&active).ok_or("scene")?;
                s.draw(pictures[&v[0]].clone(), f64::from(v[1]) / 1_000_000.)?;
                s.finish();
                fs::write(dir.join(format!("{index}.rgba")), s.rgba_readback(false)?)?;
                fs::write(dir.join(format!("{index}.grid")), s.capture_grids()?)?;
                let t = &s.state;
                println!(
                    "{} {} {} {} {}",
                    t.phase,
                    t.a,
                    t.b,
                    t.mix.to_bits(),
                    t.t.to_bits()
                );
                index += 1;
            }
            _ => return Err("unknown op".into()),
        }
    }
    Ok(())
}
