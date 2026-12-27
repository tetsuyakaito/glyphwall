// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_offscreen::gl::Offscreen;
use glyphfall_primary_engine::{
    native::{GpuMedia, Headless},
    Decision, Engine, Settings,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
fn bounded(path: &Path, root: PathBuf, secs: u64, present: bool) -> Result<(), String> {
    let decision = Decision {
        paused: false,
        unload: false,
        fps_cap: 0,
        reason: String::new(),
    };
    let run = Duration::from_secs(secs);
    #[cfg(all(windows, target_pointer_width = "64"))]
    if present {
        use glyphfall_primary_engine::native::windows::Desktop;
        let display = Desktop::new()?;
        let ctx = Offscreen::new()?;
        let mut engine = Engine::new(GpuMedia { gl: &ctx, root }, display);
        engine.set(path, Settings::default())?;
        let start = Instant::now();
        while start.elapsed() < run {
            let delay = engine.tick(|| start.elapsed().as_nanos() as i64, &decision)?;
            if !engine.active() && !engine.pending() && !engine.last_error.is_empty() {
                return Err(engine.last_error.clone());
            }
            if !engine.display.dispatch(delay.min(50))? {
                break;
            }
        }
        let (shown, frames) = (engine.display.visible(), engine.frames);
        let host = engine.display.0.error();
        let media = engine.last_error.clone();
        engine.stop();
        if !shown {
            return Err(format!("Wallpaper was not shown ({host} {media})"));
        }
        println!("Native wallpaper window reported visible after {frames} submitted frames.");
        return Ok(());
    }
    if present {
        return Err("Windows x64 only; use --headless here".into());
    }
    let ctx = Offscreen::new()?;
    let mut e = Engine::new(GpuMedia { gl: &ctx, root }, Headless::new((320, 192)));
    e.set(path, Settings::default())?;
    let start = Instant::now();
    let mut pts = 0.;
    let mut transition = None;
    while start.elapsed() < run {
        let delay = e.tick(|| start.elapsed().as_nanos() as i64, &decision)?;
        if !e.active() && !e.pending() && !e.last_error.is_empty() {
            return Err(e.last_error.clone());
        }
        if let Some(p) = e.position() {
            pts = p;
            transition = Some(e.frames);
        }
        std::thread::sleep(Duration::from_millis(delay.clamp(1, 25) as u64));
    }
    if transition.is_none() || e.frames == 0 {
        return Err("No decoded wallpaper frame produced".into());
    }
    println!(
        "Headless {}: {} frames; PTS {:.6}; readback {:016x}",
        ctx.renderer(),
        e.display.frames,
        pts,
        e.display.digest
    );
    e.stop();
    Ok(())
}
fn main() -> Result<(), String> {
    let a = std::env::args_os().skip(1).collect::<Vec<_>>();
    if a.len() != 4 || (a[0] != "--headless" && a[0] != "--present") {
        return Err(
            "usage: glyphfall-primary-engine --headless|--present ASSET_ROOT FILE SECONDS (1..60)"
                .into(),
        );
    }
    let secs = a[3]
        .to_str()
        .and_then(|x| x.parse::<u64>().ok())
        .filter(|x| (1..=60).contains(x))
        .ok_or("Expected duration 1..60 seconds")?;
    bounded(
        Path::new(&a[2]),
        PathBuf::from(&a[1]),
        secs,
        a[0] == "--present",
    )
}
