// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_offscreen::{
    gl::Offscreen,
    scene::{Effect, Frame, Scene, Settings, Size},
};
use std::{path::Path, rc::Rc};

#[test]
#[ignore = "requires an OpenGL 4.3 offscreen context"]
fn prepared_stays_usable_while_its_context_is_alive() {
    let gl = Offscreen::new().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let size = Size { w: 96, h: 72 };
    let source = (0..37 * 29)
        .flat_map(|p| [(p * 13) as u8, (p * 7 + 55) as u8, (p * 29) as u8, 255])
        .collect::<Vec<_>>();
    let frame = Rc::new(Frame::from_owned(37, 29, 1., source));
    let settings = Settings {
        effect: Effect::None,
        cols: 21,
        ..Settings::default()
    };
    // The ticket borrows the shared context, not a mutable borrow of a scene.
    let mut scene = Scene::new(&gl, root, size).unwrap();
    let first = scene.prepare(frame.clone(), settings.clone()).unwrap();
    scene.commit(first).unwrap();
    scene.draw(frame.clone(), 0.).unwrap();
    let before = scene.rgba_readback(false).unwrap();
    assert!(before.chunks_exact(4).any(|p| p[0] != p[2]));
    let mut bgra = vec![0; before.len()];
    scene.bgra_readback_into(&mut bgra).unwrap();
    for (r, b) in before.chunks_exact(4).zip(bgra.chunks_exact(4)) {
        assert_eq!(b, [r[2], r[1], r[0], r[3]]);
    }
    let stale = scene.prepare(frame.clone(), settings.clone()).unwrap();
    scene.draw(frame.clone(), 0.).unwrap();
    assert!(scene.commit(stale).unwrap_err().contains("scene revision"));
    // The original Scene may be dropped while the context still lives. A
    // different scene cannot consume its ticket and must release it safely.
    let dangling_scene_ticket = scene.prepare(frame.clone(), settings.clone()).unwrap();
    drop(scene);
    let mut next = Scene::new(&gl, root, size).unwrap();
    assert!(next
        .commit(dangling_scene_ticket)
        .unwrap_err()
        .contains("scene revision"));
    next.handoff(frame.clone(), settings).unwrap();
    next.draw(frame, 0.).unwrap();
    assert_eq!(next.rgba_readback(false).unwrap(), before);
}

#[test]
#[ignore = "requires an OpenGL 4.3 offscreen context"]
fn settled_handoff_releases_outgoing_cpu_pixels_before_next_draw() {
    let gl = Offscreen::new().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut scene = Scene::new(&gl, root, Size { w: 160, h: 96 }).unwrap();
    let settings = Settings { effect: Effect::Fall, cols: 42, ..Settings::default() };
    let old = Rc::new(Frame::from_owned(64, 48, 1., vec![110; 64 * 48 * 4]));
    scene.handoff(old.clone(), settings.clone()).unwrap();
    scene.draw(old.clone(), 60.).unwrap();
    assert!(scene.state.t >= 2.7);
    let old_owner = Rc::downgrade(&old);
    let next = Rc::new(Frame::from_owned(64, 48, 1., vec![205; 64 * 48 * 4]));
    scene.handoff(next.clone(), settings).unwrap();
    drop(old);
    assert!(old_owner.upgrade().is_none(), "retiring renderer retained the old CPU RGBA frame");
    scene.draw(next, 0.18).unwrap();
    assert_eq!(scene.rgba_readback(false).unwrap().len(), 160 * 96 * 4);
}
