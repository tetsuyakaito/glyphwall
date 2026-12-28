// SPDX-License-Identifier: GPL-3.0-or-later
#[cfg(windows)]
fn main() -> Result<(), String> {
    use glyphfall_media_native::d3d11;
    use std::{
        path::PathBuf,
        sync::{atomic::AtomicBool, Arc},
    };
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or("Expected a local video path")?);
    let mode = args.next().unwrap_or_default();
    if mode == "verify" {
        println!(
            "Matched {} hardware frames and timestamps",
            d3d11::verify(&path, 2)?
        );
        return Ok(());
    }
    if mode == "pace" {
        let mut gpu = d3d11::Decoder::open(&path, Arc::new(AtomicBool::new(false)))?;
        let tick = gpu.timing().tick;
        let mut count = 0;
        for pass in 0..2 {
            if pass != 0 {
                gpu.rewind()?;
            }
            let mut start = None;
            while let Some(frame) = gpu.next_surface()? {
                let pts = frame.time.best_effort_timestamp.ok_or("Missing PTS")?;
                let (origin, first) =
                    *start.get_or_insert_with(|| (std::time::Instant::now(), pts));
                let seconds = (pts as f64 - first as f64) * tick;
                if !(0.0..=30.0).contains(&seconds) {
                    return Err("Expected a short test clip".into());
                }
                std::thread::sleep(
                    std::time::Duration::from_secs_f64(seconds).saturating_sub(origin.elapsed()),
                );
                count += 1;
            }
        }
        println!("Paced {count} GPU surfaces without readback");
        return Ok(());
    }
    if !mode.is_empty() {
        return Err("Expected verify or pace".into());
    }
    let mut gpu = d3d11::Decoder::open(&path, Arc::new(AtomicBool::new(false)))?;
    let mut count = 0;
    while let Some(frame) = gpu.next_surface()? {
        if count == 0 {
            println!("NV12 {:?}", frame.size);
        }
        count += 1;
    }
    if count == 0 {
        return Err("Empty input".into());
    }
    println!("Decoded {count} surfaces");
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Requires Windows D3D11VA");
}
