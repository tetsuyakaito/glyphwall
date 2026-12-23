// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_offscreen::{
    gl::Offscreen,
    scene::{Effect, Frame, Scene, Settings, Size},
};
use std::{path::PathBuf, rc::Rc};
fn main() {
    let root = PathBuf::from(std::env::args_os().nth(1).expect("pinned resource root"));
    let gl = Offscreen::new().unwrap();
    let size = Size { w: 128, h: 72 };
    let frame = Rc::new(Frame::from_owned(80, 45, 1., vec![0xcc; 80 * 45 * 4]));
    let mut a = Scene::new(&gl, &root, size).unwrap();
    let mut b = Scene::new(&gl, &root, size).unwrap();
    let settings = Settings {
        effect: Effect::None,
        ..Settings::default()
    };
    let bad = a.prepare(frame.clone(), settings.clone()).unwrap();
    assert!(b
        .commit(bad)
        .unwrap_err()
        .contains("current scene revision"));
    let good = a.prepare(frame.clone(), settings.clone()).unwrap();
    a.commit(good).unwrap();
    let stale = a.prepare(frame.clone(), settings).unwrap();
    a.draw(frame, 0.).unwrap();
    assert!(a
        .commit(stale)
        .unwrap_err()
        .contains("current scene revision"));
    println!(
        "Actual EGL prepare/commit: correct scene accepted; cross-scene and stale tokens rejected."
    );
}
