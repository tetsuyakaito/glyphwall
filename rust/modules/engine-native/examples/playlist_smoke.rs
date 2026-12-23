// SPDX-License-Identifier: GPL-3.0-or-later
//! Headless real FFmpeg worker + EGL + playlist scheduling smoke.
use glyphfall_linux_daemon_control::ReplyPeer;
use glyphfall_linux_engine_state::EngineState;
use glyphfall_linux_headless_engine::{draw_output, Mode, NativeBackend, NativeEngine};
use glyphfall_offscreen::gl::Offscreen;
use glyphwall_settings::{Options, Settings};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};
#[derive(Clone, Default)]
struct Peer(Rc<RefCell<Vec<serde_json::Value>>>);
impl ReplyPeer for Peer {
    fn reply(&self, b: &[u8]) {
        self.0.borrow_mut().push(serde_json::from_slice(b).unwrap());
    }
}
fn ready(e: &mut NativeEngine<'_, Peer>, t: i64) {
    let first = Instant::now();
    while e.pending.is_some() {
        assert!(
            first.elapsed() < Duration::from_secs(8),
            "Timed out waiting for first media frame"
        );
        e.rotation_and_prepare(t);
        assert!(e.last_error.is_empty(), "{}", e.last_error);
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn main() {
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("absolute pinned resource root"),
    );
    let egl = Offscreen::new().unwrap();
    let mut e = EngineState::new(
        NativeBackend::new(&egl, root.clone(), Mode::Prefetch),
        Settings::default(),
    );
    e.set_shuffle_seed(93811);
    e.update_outputs(&[("eDP-1".into(), [160, 96])], 0).unwrap();
    let folder = root.join("examples/media");
    let start = Options::parse_for(
        &[
            "playlist".into(),
            folder.to_str().unwrap().into(),
            "--transition".into(),
            "none".into(),
            "--interval-minutes".into(),
            "1".into(),
        ],
        false,
    )
    .unwrap();
    let peer = Peer::default();
    const SEC: i64 = 1_000_000_000;
    e.select(Some(peer.clone()), &start, SEC).unwrap();
    assert!(peer.0.borrow().is_empty());
    ready(&mut e, SEC);
    let a = e.playlist.selected().unwrap().to_path_buf();
    let front = draw_output(&mut e, "eDP-1", SEC).unwrap().unwrap();
    assert_eq!(e.rotate_at, 61 * SEC);
    assert_eq!(e.rotation_and_prepare(61 * SEC - 500_000), 1);
    assert_eq!(e.request, 1);
    let deadline = e.rotate_at;
    e.rotation_and_prepare(deadline);
    ready(&mut e, deadline);
    let b = e.playlist.selected().unwrap().to_path_buf();
    let changed = draw_output(&mut e, "eDP-1", deadline).unwrap().unwrap();
    assert_ne!(a, b);
    assert_ne!(front.rgba, changed.rgba);
    assert_eq!(changed.request_id, 2);
    e.manual_pause_command("pause", deadline).unwrap();
    let paused = draw_output(&mut e, "eDP-1", deadline + 120 * SEC)
        .unwrap()
        .unwrap();
    assert_eq!(paused.rgba, changed.rgba);
    assert_eq!(e.rotation_and_prepare(deadline + 120 * SEC), 1000);
    assert_eq!(e.request, 2);
    e.manual_pause_command("resume", deadline + 120 * SEC)
        .unwrap();
    assert_eq!(e.rotate_at, deadline + 180 * SEC);
    let prev = Options::parse_for(&["prev".into()], false).unwrap();
    e.select(Some(peer.clone()), &prev, deadline + 121 * SEC)
        .unwrap();
    ready(&mut e, deadline + 121 * SEC);
    let back = draw_output(&mut e, "eDP-1", deadline + 121 * SEC)
        .unwrap()
        .unwrap();
    assert_eq!(e.playlist.selected(), Some(a.as_path()));
    assert_eq!(back.rgba, front.rgba);
    assert_eq!(back.request_id, 3);
    assert_eq!(
        *peer.0.borrow(),
        vec![
            serde_json::json!({"ok":true,"id":1}),
            serde_json::json!({"ok":true,"id":3})
        ]
    );
    println!("Real FFmpeg + EGL playlist: {} -> {} -> {}, deadline/pause/resume/previous and {} pixels per frame verified.",
        a.file_name().unwrap().to_string_lossy(),b.file_name().unwrap().to_string_lossy(),
        a.file_name().unwrap().to_string_lossy(),back.rgba.len()/4);
}
