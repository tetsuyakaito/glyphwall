// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_offscreen::{
    gl::Offscreen,
    scene::{Effect, Frame, Picture, Scene, Settings, Size},
};
use std::{path::Path, rc::Rc};

fn picture() -> Picture {
    let (w, h) = (217, 133);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            rgba.extend([(x + y * 3) as u8, (x * 7 + y) as u8, (x ^ y * 2) as u8, 255]);
        }
    }
    Rc::new(Frame::from_owned(w as i32, h as i32, 1., rgba))
}

fn check_channels(root: &Path) -> Result<(), String> {
    let ctx = Offscreen::new()?;
    let mut pairs = 0;
    let mut pixels = 0;
    for (w, h) in [(191, 123), (320, 192), (384, 241)] {
        let mut scene = Scene::new(&ctx, root, Size { w, h })?;
        let mut buf = vec![0; (w * h * 4) as usize];
        if scene.bgra_readback_into(&mut buf[..3]).is_ok() {
            return Err("accepted undersized DIB".into());
        }
        for effect in [Effect::Fall, Effect::Wipe, Effect::None] {
            let p = picture();
            scene.handoff(
                p.clone(),
                Settings {
                    effect,
                    ..Settings::default()
                },
            )?;
            for time in [0., 0.25, 1., 3., 5.1] {
                scene.draw(p.clone(), time)?;
                scene.bgra_readback_into(&mut buf)?;
                let rgba = scene.rgba_readback(false)?;
                if !rgba
                    .chunks_exact(4)
                    .zip(buf.chunks_exact(4))
                    .all(|(a, b)| b == [a[2], a[1], a[0], a[3]])
                {
                    return Err(format!("BGRA mismatch: {w}x{h} time {time}"));
                }
                pairs += 1;
                pixels += w * h;
            }
        }
    }
    println!(
        "{}: {} repeated GPU readback comparisons; {} pixels exact (bottom-up BGRA).",
        ctx.renderer(),
        pairs,
        pixels
    );
    Ok(())
}

#[cfg(all(windows, target_pointer_width = "64"))]
fn publish(root: &Path) -> Result<(), String> {
    use glyphfall_win_present::{native::BgraFrame, Presentation};
    // Deliberately separate: the GL context and its drawable are not children
    // of Explorer, and the GDI edge never swaps a monitor-sized WGL surface.
    let mut desktop = Presentation::desktop()?;
    let ctx = Offscreen::new()?;
    let (w, h) = desktop.outputs().size;
    let mut scene = Scene::new(&ctx, root, Size { w, h })?;
    let pic = picture();
    scene.handoff(pic.clone(), Settings::default())?;
    let start = std::time::Instant::now();
    // Do not ask Explorer to split before a frame is ready.
    scene.draw(pic.clone(), 0.)?;
    desktop.begin();
    while start.elapsed().as_secs_f64() < 4. {
        if !unsafe { desktop.dispatch(0, 16) }? {
            break;
        }
        let output = desktop.outputs();
        if !output.ready {
            continue;
        }
        if output.size != (w, h) {
            return Err("display resized during bounded smoke probe".into());
        }
        scene.draw(pic.clone(), start.elapsed().as_secs_f64())?;
        desktop.submit(
            (w, h),
            BgraFrame::Readback(&mut |out| scene.bgra_readback_into(out)),
        )?;
        desktop.present();
    }
    let was_visible = desktop.visible();
    let error = desktop.error();
    desktop.hide();
    if !was_visible {
        return Err(format!("wallpaper did not become visible: {error}"));
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let root = args
        .first()
        .ok_or("usage: glyphfall-win-present-wgl ASSET_ROOT [--present]")?;
    #[cfg(all(windows, target_pointer_width = "64"))]
    if args.get(1).is_some_and(|v| v == "--present") {
        return publish(Path::new(root));
    }
    if args.len() != 1 {
        return Err("unknown or unsupported argument".into());
    }
    check_channels(Path::new(root))
}
