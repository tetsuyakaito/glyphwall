// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_daemon::{
    decode, run, validate, Daemon, Decision, Engine, PathLookup, Peer, Snapshot, Stamp,
};
use glyphwall_settings::{Options, Settings};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::{Path, PathBuf},
    rc::Rc,
};
type Trace = Rc<RefCell<Vec<String>>>;
struct RecordingPeer {
    label: &'static str,
    trace: Trace,
    replies: Rc<RefCell<Vec<Value>>>,
}
impl Peer for RecordingPeer {
    fn reply(self, reply: Value) {
        self.trace
            .borrow_mut()
            .push(format!("reply {}", self.label));
        self.replies.borrow_mut().push(reply);
    }
}
fn peer(trace: &Trace, label: &'static str) -> (RecordingPeer, Rc<RefCell<Vec<Value>>>) {
    let r = Rc::new(RefCell::new(vec![]));
    (
        RecordingPeer {
            label,
            trace: trace.clone(),
            replies: r.clone(),
        },
        r,
    )
}
struct Paths;
impl PathLookup for Paths {
    fn regular_canonical(&self, path: &str) -> Result<PathBuf, String> {
        if path.starts_with("/media/") {
            Ok(path.into())
        } else if Path::new(path).is_absolute() && Path::new(path).is_file() {
            std::fs::canonicalize(path).map_err(|e| e.to_string())
        } else {
            Err(format!("No regular local file: {path}"))
        }
    }
}
#[derive(Default)]
struct FakeEngine {
    trace: Trace,
    pending: bool,
    commits: bool,
    fail_decode: bool,
    fail_after_commit: bool,
    selection_revision: u64,
    last: String,
    no_display: bool,
    wait_failure: bool,
    host_quit: bool,
    tick_count: u32,
    tick_delay: Option<i32>,
    started: Vec<(PathBuf, Settings, u64)>,
    adjusted: Vec<(Settings, Stamp)>,
    restoring: Vec<(PathBuf, Settings)>,
    initialized: usize,
    policy: Option<Decision>,
    sampled: Vec<Decision>,
    adjust_failure: bool,
    stops: u32,
}
impl Engine for FakeEngine {
    fn power_decision(&mut self, _: &mut dyn FnMut() -> Stamp, manual: bool) -> Decision {
        self.policy
            .clone()
            .unwrap_or_else(|| glyphfall_windows_daemon::power::manual_decision(manual))
    }
    fn tick(
        &mut self,
        clock: &mut dyn FnMut() -> Stamp,
        decision: &Decision,
    ) -> Result<i32, String> {
        self.sampled.push(decision.clone());
        let paused = decision.paused;
        let begin = clock();
        self.trace
            .borrow_mut()
            .push(format!("tick {begin} {paused}"));
        self.tick_count += 1;
        if self.pending && self.commits {
            self.pending = false;
            self.last = if self.fail_decode {
                "bad decode".into()
            } else {
                self.selection_revision = self.selection_revision.wrapping_add(1);
                String::new()
            };
            if !self.fail_decode && self.fail_after_commit {
                self.last = "late frame error".into();
                return Err(self.last.clone());
            }
        }
        let end = clock();
        Ok((self.tick_delay.unwrap_or(17) - (end - begin) as i32).max(0))
    }
    fn dispatch(&mut self, delay: i32) -> Result<bool, String> {
        self.trace.borrow_mut().push(format!("wait {delay}"));
        if self.wait_failure {
            Err("host wait failed".into())
        } else {
            Ok(!self.host_quit)
        }
    }
    fn set(&mut self, path: &Path, s: Settings, id: u64) -> Result<(), String> {
        if path == Path::new("/media/fail-open") {
            return Err("open failed".into());
        }
        self.trace
            .borrow_mut()
            .push(format!("prepare {}", path.display()));
        self.started.push((path.into(), s, id));
        self.pending = true;
        Ok(())
    }
    fn set_restoring(&mut self, path: &Path, s: Settings, id: u64) -> Result<(), String> {
        self.set(path, s, id)?;
        self.restoring.push((path.into(), s));
        Ok(())
    }
    fn initialize_output(&mut self) {
        self.initialized += 1;
    }
    fn adjust(&mut self, s: Settings, clock: &mut dyn FnMut() -> Stamp) -> Result<(), String> {
        if self.adjust_failure {
            return Err("adjust render failed".into());
        }
        self.adjusted.push((s, clock()));
        Ok(())
    }
    fn cancel_pending(&mut self) {
        self.pending = false;
        self.trace.borrow_mut().push("cancel".into());
    }
    fn pending(&self) -> bool {
        self.pending
    }
    fn selection_revision(&self) -> u64 {
        self.selection_revision
    }
    fn media_error(&self) -> &str {
        &self.last
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            size: if self.no_display {
                None
            } else {
                Some((2560, 1600))
            },
            phase: "fall",
            gpu: "fake GPU".into(),
            width: 80,
            fps: 59.5,
            pts: 1.25,
            host_error: "mock host".into(),
            visible: false,
            frames: 28,
            missed: 2,
            present_ms: 2.5,
        }
    }
    fn retry(&mut self) {
        self.trace.borrow_mut().push("retry".into());
    }
    fn stop(&mut self) {
        self.stops += 1;
        self.trace.borrow_mut().push("hide".into());
    }
}
fn options(v: &[&str]) -> Options {
    let args = v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let bytes =
        glyphfall_wire::encode_request(glyphfall_wire::Transport::WindowsMessagePipe, &args)
            .unwrap();
    decode(&bytes).unwrap()
}
fn fixture() -> (Daemon<FakeEngine, RecordingPeer, Paths>, Trace) {
    let f = FakeEngine::default();
    let trace = f.trace.clone();
    let mut daemon = Daemon::new(
        f,
        Paths,
        Settings {
            fps: 24,
            ..Settings::default()
        },
    );
    daemon.set_shuffle_seed(42);
    (daemon, trace)
}
#[test]
fn one_authenticated_message_per_tick_dispatch_then_accept_and_stop() {
    let (mut daemon, trace) = fixture();
    let (a, ar) = peer(&trace, "status");
    let (b, br) = peer(&trace, "stop");
    let (no, nr) = peer(&trace, "never");
    let mut queue = VecDeque::from([
        (a, options(&["status"])),
        (b, options(&["stop"])),
        (no, options(&["status"])),
    ]);
    let timer = Cell::new(0);
    run(
        &mut daemon,
        || {
            let n = timer.get();
            timer.set(n + 5);
            n
        },
        || {
            trace.borrow_mut().push("accept".into());
            Ok(queue.pop_front())
        },
        || false,
    )
    .unwrap();
    assert_eq!(
        *trace.borrow(),
        [
            "tick 0 false",
            "wait 12",
            "accept",
            "reply status",
            "tick 10 false",
            "wait 12",
            "accept",
            "reply stop",
            "hide"
        ]
    );
    assert_eq!(queue.len(), 1);
    assert!(nr.borrow().is_empty());
    assert_eq!(daemon.engine.stops, 1);
    assert_eq!(ar.borrow()[0]["backend"], "windows");
    assert_eq!(ar.borrow()[0]["visible"], false);
    assert_eq!(ar.borrow()[0]["outputs"][0]["source"], "");
    assert_eq!(ar.borrow()[0]["live_settings"], true);
    assert_eq!(br.borrow()[0], json!({"ok":true}));
}
#[test]
fn set_reply_is_deferred_superseded_or_committed_with_request_ids() {
    let (mut d, tr) = fixture();
    let (a, ar) = peer(&tr, "old");
    d.command(a, options(&["set", "/media/a"]), &mut || 9);
    assert_eq!(d.status()["pending"], "/media/a");
    assert!(ar.borrow().is_empty());
    d.iteration(&mut || 1, &mut || Ok(None)).unwrap();
    assert!(ar.borrow().is_empty());
    let (b, br) = peer(&tr, "new");
    d.command(
        b,
        options(&[
            "set",
            "/media/b",
            "--fps",
            "60",
            "--mono",
            "--transition",
            "wipe",
        ]),
        &mut || 9,
    );
    assert_eq!(
        ar.borrow()[0],
        json!({"error":"Superseded by a newer selection","id":1})
    );
    assert!(br.borrow().is_empty());
    assert_eq!(d.engine.started.last().unwrap().1.fps, 60);
    assert_eq!(d.engine.started.iter().map(|r| r.2).collect::<Vec<_>>(), [1, 2]);
    d.engine.commits = true;
    d.iteration(&mut || 1, &mut || Ok(None)).unwrap();
    assert_eq!(br.borrow()[0], json!({"ok":true,"id":2}));
    let status = d.status();
    assert_eq!(status["outputs"][0]["id"], 2);
    assert_eq!(status["outputs"][0]["source"], "/media/b");
    assert_eq!(status["outputs"][0]["settings"]["mono"], true);
    assert_eq!(status["outputs"][0]["settings"]["transition"], "wipe");
    assert_eq!(status["outputs"][0]["fps"], 59.5);
}
#[test]
fn same_source_without_replay_preserves_current_scene_and_cancels_pending() {
    let (mut d, tr) = fixture();
    let (a, ar) = peer(&tr, "first");
    d.command(a, options(&["set", "/media/a"]), &mut || 9);
    d.engine.commits = true;
    d.iteration(&mut || 1, &mut || Ok(None)).unwrap();
    assert_eq!(ar.borrow()[0], json!({"ok":true,"id":1}));
    let (b, br) = peer(&tr, "pending");
    d.command(b, options(&["set", "/media/b"]), &mut || 9);
    let (c, cr) = peer(&tr, "same");
    d.command(c, options(&["set", "/media/a"]), &mut || 9);
    assert_eq!(
        br.borrow()[0],
        json!({"error":"Superseded by a newer selection","id":2})
    );
    assert_eq!(cr.borrow()[0], json!({"ok":true,"id":3}));
    assert_eq!(d.status()["outputs"][0]["id"], 1);
    assert_eq!(d.engine.started.len(), 2);
    let (r, rr) = peer(&tr, "replay");
    d.command(r, options(&["set", "/media/a", "--replay"]), &mut || 9);
    assert!(rr.borrow().is_empty());
    d.iteration(&mut || 1, &mut || Ok(None)).unwrap();
    assert_eq!(rr.borrow()[0], json!({"ok":true,"id":4}));
    assert_eq!(d.status()["outputs"][0]["id"], 4);
}
#[test]
fn malformed_unknown_and_unimplemented_requests_are_not_dispatched() {
    let (mut d, tr) = fixture();
    assert_eq!(
        decode(br#"{"version":2,"args":["status"]}"#).unwrap_err(),
        "Unsupported protocol"
    );
    assert_eq!(
        decode(br#"{"version":1,"args":["daemon"]}"#).unwrap_err(),
        "Not a client command"
    );
    assert_eq!(
        decode(br#"{"version":1,"args":["capture"]}"#).unwrap_err(),
        "Not a client command"
    );
    assert_eq!(
        decode(br#"{"version":1,"args":["status","--fps","2"]}"#).unwrap_err(),
        "Unknown or duplicate option --fps"
    );
    for (a, error) in [
        (
            vec!["set", "/media/a", "--output", "secondary"],
            "Unknown output 'secondary'. See glyphfall status",
        ),
        (
            vec!["set", "relative.mp4"],
            "No regular local file: relative.mp4",
        ),
    ] {
        let (p, r) = peer(&tr, "bad");
        d.command(p, options(&a), &mut || 9);
        assert_eq!(r.borrow()[0], json!({"error":error}));
    }
    assert!(d.engine.started.is_empty());
}
#[test]
fn codec_settings_default_pause_retry_and_decode_failure_are_visible() {
    let (mut d, tr) = fixture();
    let (p, rec) = peer(&tr, "set");
    d.command(p, options(&["set", "/media/a"]), &mut || 9);
    assert_eq!(d.engine.started[0].1.fps, 24);
    d.engine.commits = true;
    d.engine.fail_decode = true;
    d.iteration(&mut || 0, &mut || Ok(None)).unwrap();
    assert_eq!(rec.borrow()[0], json!({"error":"bad decode","id":1}));
    assert_eq!(d.status()["last_error"], "bad decode");
    assert_eq!(d.status()["outputs"][0]["source"], "");
    for (a, v) in [
        ("pause", true),
        ("resume", false),
        ("toggle", true),
        ("toggle", false),
    ] {
        let (p, r) = peer(&tr, a);
        d.command(p, options(&[a]), &mut || 9);
        assert_eq!(r.borrow()[0], json!({"ok":true}));
        assert_eq!(d.status()["manual_paused"], v);
        d.iteration(&mut || 0, &mut || Ok(None)).unwrap();
        assert!(tr.borrow().iter().any(|r| r == &format!("tick 0 {v}")));
    }
    let (p, r) = peer(&tr, "retry");
    d.command(p, options(&["retry"]), &mut || 9);
    assert_eq!(r.borrow()[0], json!({"ok":true}));
    assert!(tr.borrow().iter().any(|r| r == "retry"));
    assert_eq!(validate(vec!["retry".into()]).unwrap().0, "retry");
}
#[test]
fn wait_failure_and_host_exit_hide_and_resolve_waiting_peer() {
    for failed in [true, false] {
        let (mut d, tr) = fixture();
        let (p, r) = peer(&tr, "pending");
        d.command(p, options(&["set", "/media/a"]), &mut || 9);
        d.engine.wait_failure = failed;
        d.engine.host_quit = !failed;
        let result = run(
            &mut d,
            || 1,
            || panic!("must not accept after host died"),
            || false,
        );
        assert_eq!(result.is_err(), failed);
        assert_eq!(d.engine.stops, 1);
        assert_eq!(r.borrow()[0], json!({"error":"Daemon stopped","id":1}));
        d.shutdown();
        assert_eq!(d.engine.stops, 1);
    }
}

#[test]
fn commit_ack_precedes_a_fault_in_the_subsequent_draw() {
    let (mut d, tr) = fixture();
    let (p, r) = peer(&tr, "set");
    d.command(p, options(&["set", "/media/a"]), &mut || 9);
    d.engine.commits = true;
    d.engine.fail_after_commit = true;
    let outcome = d.iteration(&mut || 0, &mut || Ok(None));
    assert_eq!(outcome, Err("late frame error".into()));
    assert_eq!(r.borrow()[0], json!({"ok":true,"id":1}));
    assert_eq!(d.status()["outputs"][0]["id"], 1);
    assert_eq!(d.status()["last_error"], "late frame error");
}

#[test]
fn adjust_overlay_preserves_active_unrelated_settings_and_launch_defaults() {
    let (mut d, tr) = fixture();
    let (p, r) = peer(&tr, "empty-adjust");
    d.command(p, options(&["adjust", "--fps", "50"]), &mut || 0);
    assert_eq!(
        r.borrow()[0]["error"],
        "No active wallpaper on the selected output."
    );
    let (s, set) = peer(&tr, "set");
    d.command(
        s,
        options(&[
            "set",
            "/media/a",
            "--mono",
            "--cols",
            "90",
            "--duration-ms",
            "500",
            "--fit",
            "contain",
            "--transition",
            "wipe",
        ]),
        &mut || 0,
    );
    let (p, r) = peer(&tr, "pending");
    d.command(p, options(&["adjust", "--fps", "50"]), &mut || 0);
    assert_eq!(
        r.borrow()[0]["error"],
        "Wallpaper switch pending. Wait for it to finish and edit again."
    );
    assert!(d.engine.adjusted.is_empty());
    d.engine.commits = true;
    d.iteration(&mut || 1, &mut || Ok(None)).unwrap();
    assert_eq!(set.borrow()[0]["id"], 1);
    let (p, r) = peer(&tr, "unknown-output");
    d.command(
        p,
        options(&["adjust", "--output", "gone", "--fps", "50"]),
        &mut || 2,
    );
    assert_eq!(r.borrow()[0]["error"], "Output no longer available: gone");
    let (p, r) = peer(&tr, "changed");
    d.command(
        p,
        options(&["adjust", "--output", "Primary display", "--fps", "50"]),
        &mut || 9,
    );
    assert_eq!(r.borrow()[0], json!({"ok":true}));
    let status = d.status();
    let s = &status["outputs"][0]["settings"];
    assert_eq!(s["fps"], 50);
    assert_eq!(s["cols"], 90);
    assert_eq!(s["mono"], true);
    assert_eq!(s["fit"], "contain");
    assert_eq!(s["transition"], "wipe");
    assert_eq!(s["duration-ms"], 500);
    assert_eq!(status["outputs"][0]["id"], 1);
    assert_eq!(status["request_id"], 1);
    assert_eq!(d.engine.adjusted.last().unwrap().1, 9);
    d.engine.adjust_failure = true;
    let (p, r) = peer(&tr, "prepare-error");
    d.command(p, options(&["adjust", "--cols", "200"]), &mut || 10);
    assert_eq!(r.borrow()[0]["error"], "adjust render failed");
    assert_eq!(d.status()["outputs"][0]["settings"]["cols"], 90);
    let (p, _) = peer(&tr, "fresh-set");
    d.command(p, options(&["set", "/media/b"]), &mut || 11);
    let defaults = d.engine.started.last().unwrap().1;
    assert_eq!(defaults.fps, 24);
    assert_eq!(defaults.cols, 0);
    assert!(!defaults.mono);
    d.shutdown();
}

struct FolderFixture(std::path::PathBuf);
impl FolderFixture {
    fn create(label: &str, n: usize) -> Self {
        let p =
            std::env::temp_dir().join(format!("gf-win-playlist-{}-{label}", std::process::id()));
        std::fs::create_dir(&p).unwrap();
        for i in 0..n {
            std::fs::write(p.join(format!("{i:02}.png")), b"fixture").unwrap();
        }
        std::fs::write(p.join("not-a-wallpaper.txt"), b"fixture").unwrap();
        Self(p)
    }
    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}
impl Drop for FolderFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
const SEC: i64 = 1_000_000_000;
fn pump(d: &mut Daemon<FakeEngine, RecordingPeer, Paths>, s: i64) {
    d.iteration(&mut || s * SEC, &mut || Ok(None)).unwrap();
}
fn cmd_at(
    d: &mut Daemon<FakeEngine, RecordingPeer, Paths>,
    tr: &Trace,
    label: &'static str,
    args: &[&str],
    s: i64,
) -> Rc<RefCell<Vec<Value>>> {
    let (p, r) = peer(tr, label);
    d.command(p, options(args), &mut || s * SEC);
    r
}

#[test]
fn playlist_commit_next_prev_and_live_adjust_keep_source_order_and_preferences() {
    let f = FolderFixture::create("commit", 3);
    let (mut d, tr) = fixture();
    let r = cmd_at(
        &mut d,
        &tr,
        "start",
        &[
            "playlist",
            f.path(),
            "--fps",
            "50",
            "--mono",
            "--cols",
            "90",
            "--output",
            "Primary display",
        ],
        0,
    );
    assert!(r.borrow().is_empty());
    assert_eq!(d.status()["playlist_count"], 0);
    d.engine.commits = true;
    pump(&mut d, 0);
    assert_eq!(r.borrow()[0], json!({"ok":true,"id":1}));
    let started = d.status();
    assert_eq!(started["playlist_count"], 3);
    assert_eq!(started["playlist_output"], "Primary display");
    assert_eq!(started["interval_minutes"], 2);
    let first = started["outputs"][0]["source"].clone();
    let adj = cmd_at(&mut d, &tr, "edit", &["adjust", "--fps", "35"], 1);
    assert_eq!(adj.borrow()[0], json!({"ok":true}));
    let r = cmd_at(&mut d, &tr, "next", &["next"], 2);
    assert!(r.borrow().is_empty());
    pump(&mut d, 3);
    assert_eq!(r.borrow()[0], json!({"ok":true,"id":2}));
    let next = d.status();
    assert_ne!(next["outputs"][0]["source"], first);
    assert_eq!(next["outputs"][0]["settings"]["fps"], 35);
    assert_eq!(next["outputs"][0]["settings"]["cols"], 90);
    assert_eq!(next["outputs"][0]["settings"]["mono"], true);
    cmd_at(&mut d, &tr, "prev", &["prev"], 4);
    pump(&mut d, 5);
    assert_eq!(d.status()["outputs"][0]["source"], first);
    let failed = cmd_at(&mut d, &tr, "unknown", &["next", "--output", "other"], 6);
    assert_eq!(
        failed.borrow()[0]["error"],
        "Unknown output 'other'. See glyphfall status"
    );
    d.shutdown();
}
#[test]
fn paused_timer_freezes_and_failed_candidates_do_not_replace_committed_file() {
    let f = FolderFixture::create("timer", 4);
    let (mut d, tr) = fixture();
    d.engine.commits = true;
    let r = cmd_at(
        &mut d,
        &tr,
        "start",
        &["playlist", f.path(), "--interval-minutes", "1"],
        0,
    );
    pump(&mut d, 0);
    assert_eq!(r.borrow()[0]["id"], 1);
    let first = d.status()["outputs"][0]["source"].clone();
    cmd_at(&mut d, &tr, "pause", &["pause"], 30);
    pump(&mut d, 100);
    assert_eq!(d.engine.started.len(), 1);
    cmd_at(&mut d, &tr, "resume", &["resume"], 130);
    pump(&mut d, 159);
    assert_eq!(d.engine.started.len(), 1);
    d.engine.fail_decode = true;
    pump(&mut d, 160);
    assert_eq!(d.engine.started.len(), 2);
    assert_eq!(d.status()["outputs"][0]["source"], first);
    assert_eq!(d.status()["last_error"], "bad decode");
    pump(&mut d, 161);
    pump(&mut d, 162);
    assert_eq!(d.engine.started.len(), 4);
    assert_eq!(d.status()["outputs"][0]["source"], first);
    pump(&mut d, 163);
    pump(&mut d, 221);
    assert_eq!(d.engine.started.len(), 4);
    d.engine.fail_decode = false;
    pump(&mut d, 222);
    assert_eq!(d.engine.started.len(), 5);
    assert_ne!(d.status()["outputs"][0]["source"], first);
    assert_eq!(d.status()["interval_minutes"], 1);
    d.shutdown();
}
#[test]
fn pending_folder_navigation_and_set_interval_are_transactional() {
    let f = FolderFixture::create("pending", 3);
    let (mut d, tr) = fixture();
    let early = cmd_at(
        &mut d,
        &tr,
        "norotation",
        &["rotation", "--interval-minutes", "1"],
        0,
    );
    assert_eq!(
        early.borrow()[0]["error"],
        "Apply a wallpaper from a folder with at least two files first."
    );
    let chosen = f.0.join("01.png");
    let first = cmd_at(
        &mut d,
        &tr,
        "set",
        &["set", chosen.to_str().unwrap(), "--interval-minutes", "1"],
        0,
    );
    let blocked = cmd_at(
        &mut d,
        &tr,
        "rotation",
        &["rotation", "--interval-minutes", "2"],
        0,
    );
    assert_eq!(
        blocked.borrow()[0]["error"],
        "Wait for the current wallpaper switch to finish."
    );
    let next = cmd_at(&mut d, &tr, "next", &["next"], 1);
    assert_eq!(
        first.borrow()[0],
        json!({"error":"Superseded by a newer selection","id":1})
    );
    assert!(next.borrow().is_empty());
    d.engine.commits = true;
    pump(&mut d, 2);
    assert_eq!(next.borrow()[0], json!({"ok":true,"id":2}));
    assert_ne!(d.status()["outputs"][0]["source"], json!(chosen));
    assert_eq!(d.status()["playlist_count"], 3);
    d.engine.commits = false;
    pump(&mut d, 62);
    assert!(!d.status()["pending"].as_str().unwrap().is_empty());
    let r = cmd_at(
        &mut d,
        &tr,
        "stop-rotation",
        &["rotation", "--interval-minutes", "0"],
        63,
    );
    assert_eq!(r.borrow()[0], json!({"ok":true}));
    assert_eq!(d.status()["pending"], "");
    assert_eq!(d.status()["interval_minutes"], 0);
    d.engine.commits = true;
    let one = cmd_at(&mut d, &tr, "single", &["set", "/media/ordinary"], 70);
    pump(&mut d, 70);
    assert!(one.borrow()[0]["ok"].as_bool().unwrap());
    assert_eq!(d.status()["playlist_active"], false);
    assert_eq!(d.status()["playlist_count"], 3); // original retains manual history
    d.shutdown();
}

#[test]
fn one_member_deck_disables_rotation_and_cannot_navigate() {
    let f = FolderFixture::create("oneshot", 1);
    let (mut d, tr) = fixture();
    d.engine.commits = true;
    cmd_at(
        &mut d,
        &tr,
        "start",
        &["playlist", f.path(), "--interval-minutes", "15"],
        0,
    );
    pump(&mut d, 0);
    assert_eq!(d.status()["interval_minutes"], 0);
    let r = cmd_at(&mut d, &tr, "next", &["next"], 1);
    assert_eq!(
        r.borrow()[0]["error"],
        "The folder contains only one supported wallpaper."
    );
    d.shutdown();
}

#[test]
fn pausing_cancels_only_timed_candidates_not_interactive_set() {
    let f = FolderFixture::create("pause-cancel", 4);
    let (mut d, tr) = fixture();
    d.engine.commits = true;
    cmd_at(
        &mut d,
        &tr,
        "start",
        &["playlist", f.path(), "--interval-minutes", "1"],
        0,
    );
    pump(&mut d, 0);
    let first = d.status()["outputs"][0]["source"].clone();
    d.engine.commits = false;
    pump(&mut d, 60);
    let cancelled = d.status()["pending"].clone();
    assert_ne!(cancelled, "");
    cmd_at(&mut d, &tr, "pause", &["pause"], 61);
    assert_eq!(d.status()["pending"], "");
    assert_eq!(d.status()["outputs"][0]["source"], first);
    cmd_at(&mut d, &tr, "resume", &["resume"], 121);
    pump(&mut d, 121);
    assert_ne!(d.status()["pending"], cancelled);
    let p = cmd_at(&mut d, &tr, "set", &["set", "/media/interactive"], 122);
    cmd_at(&mut d, &tr, "pause", &["pause"], 123);
    assert_eq!(d.status()["pending"], "/media/interactive");
    assert!(p.borrow().is_empty());
    d.engine.commits = true;
    pump(&mut d, 130);
    assert_eq!(p.borrow()[0]["ok"], true);
    assert_eq!(d.status()["outputs"][0]["source"], "/media/interactive");
    d.shutdown();
}

#[test]
fn persisted_session_is_written_only_for_committed_selection_and_preserves_defaults() {
    use glyphfall_windows_daemon::state::{Kind, SessionRecord, Store};
    let root = FolderFixture::create("private-state", 0);
    let store = Store::at(root.0.join("state")).unwrap();
    let (mut d, tr) = fixture();
    d.load_startup(store.clone(), false, &mut || 0);
    assert_eq!(d.engine.initialized, 0);
    let r = cmd_at(
        &mut d,
        &tr,
        "set",
        &["set", "/media/a", "--fps", "60", "--cols", "96", "--mono"],
        0,
    );
    assert!(r.borrow().is_empty());
    assert!(store.read(Kind::Session).unwrap().is_none());
    d.engine.commits = true;
    pump(&mut d, 1);
    let written = || SessionRecord::decode(&store.read(Kind::Session).unwrap().unwrap()).unwrap();
    let snap = written();
    assert_eq!(snap.source, "/media/a");
    assert_eq!(snap.settings.fps, 60);
    assert_eq!(snap.settings.cols, 96);
    assert!(snap.settings.mono);
    assert!(!snap.manual);
    assert!(!snap.playlist);
    cmd_at(&mut d, &tr, "pause", &["pause"], 2);
    cmd_at(&mut d, &tr, "adjust", &["adjust", "--fps", "32"], 3);
    let newer = written();
    assert!(newer.manual);
    assert_eq!(newer.settings.fps, 32);
    assert_eq!(newer.settings.cols, 96);
    assert!(newer.settings.mono);
    assert!(!root.0.join("state/config.json").exists());
    d.engine.commits = false;
    cmd_at(&mut d, &tr, "second", &["set", "/media/other"], 4);
    cmd_at(&mut d, &tr, "stop", &["stop"], 5);
    d.shutdown();
    assert_eq!(written(), newer);
}
#[test]
fn startup_recovers_playlist_history_settings_and_manual_pause_transactionally() {
    use glyphfall_windows_daemon::state::{History, Kind, PlaylistRecord, SessionRecord, Store};
    let folder = FolderFixture::create("restore-state-media", 3);
    let root = FolderFixture::create("restore-state-dir", 0);
    let store = Store::at(root.0.join("state")).unwrap();
    let source = folder.0.join("01.png").to_string_lossy().into_owned();
    let playlist = PlaylistRecord {
        directory: folder.path().into(),
        selected: source.clone(),
    };
    let record = SessionRecord {
        source: source.clone(),
        settings: Settings {
            cols: 91,
            fps: 33,
            mono: true,
            ..Settings::default()
        },
        manual: true,
        playlist: true,
        minutes: 1,
        history: History {
            order: vec![2, 1, 0],
            position: 1,
            files: ["00.png", "01.png", "02.png"].map(str::to_owned).to_vec(),
        },
    };
    store.write(Kind::Playlist, &playlist.encode()).unwrap();
    store.write(Kind::Session, &record.encode()).unwrap();
    let data = std::fs::read(root.0.join("state/session.json")).unwrap();
    let (mut d, tr) = fixture();
    d.load_startup(store.clone(), true, &mut || 10 * SEC);
    assert_eq!(d.status()["pending"], source);
    assert_eq!(d.engine.restoring.len(), 1);
    assert_eq!(d.engine.initialized, 1);
    assert_eq!(d.engine.restoring[0].1, record.settings);
    assert_eq!(d.engine.started[0].2, 1);
    assert_eq!(
        std::fs::read(root.0.join("state/session.json")).unwrap(),
        data
    );
    d.engine.commits = true;
    pump(&mut d, 20);
    let status = d.status();
    assert_eq!(status["pending"], "");
    assert_eq!(status["outputs"][0]["source"], source);
    assert_eq!(status["outputs"][0]["settings"]["cols"], 91);
    assert_eq!(status["manual_paused"], true);
    assert_eq!(status["interval_minutes"], 1);
    pump(&mut d, 100);
    assert_eq!(d.engine.started.len(), 1);
    cmd_at(&mut d, &tr, "next", &["next"], 110);
    pump(&mut d, 111);
    assert_eq!(
        d.status()["outputs"][0]["source"],
        folder.0.join("00.png").to_string_lossy().as_ref()
    );
    assert_eq!(d.status()["outputs"][0]["settings"]["fps"], 33);
    assert_eq!(
        PlaylistRecord::decode(&store.read(Kind::Playlist).unwrap().unwrap())
            .unwrap()
            .selected,
        folder.0.join("00.png").to_string_lossy().as_ref()
    );
    d.shutdown();
}
#[test]
fn corrupt_or_unavailable_restore_leaves_file_intact_and_daemon_responsive() {
    use glyphfall_windows_daemon::state::{Kind, Store};
    let root = FolderFixture::create("corrupt-state", 0);
    let store = Store::at(root.0.join("state")).unwrap();
    let malformed =
        json!({"playlist":false,"source":"relative-film.mp4","manual":false,"settings":{}});
    store.write(Kind::Session, &malformed).unwrap();
    let (mut d, tr) = fixture();
    d.load_startup(store.clone(), true, &mut || 0);
    assert!(d.status()["last_error"]
        .as_str()
        .unwrap()
        .starts_with("Restore: No regular local file"));
    assert!(d.engine.restoring.is_empty());
    assert_eq!(store.read(Kind::Session), Ok(Some(malformed)));
    let retry = cmd_at(&mut d, &tr, "retry", &["retry"], 0);
    assert_eq!(retry.borrow()[0]["ok"], true);
    d.shutdown();
}

#[test]
fn playlist_metadata_is_loaded_without_replaying_wallpaper_when_restore_not_requested() {
    use glyphfall_windows_daemon::state::{Kind, PlaylistRecord, Store};
    let folder = FolderFixture::create("metadata-media", 2);
    let root = FolderFixture::create("metadata-state", 0);
    let store = Store::at(root.0.join("state")).unwrap();
    let record = PlaylistRecord {
        directory: folder.path().into(),
        selected: folder.0.join("01.png").to_string_lossy().into(),
    };
    store.write(Kind::Playlist, &record.encode()).unwrap();
    store
        .write(
            Kind::Session,
            &json!({"source":"/media/never","settings":{},"manual":false,"playlist":false}),
        )
        .unwrap();
    let (mut d, _) = fixture();
    d.load_startup(store.clone(), false, &mut || 0);
    assert!(!d.engine.pending());
    assert!(d.engine.started.is_empty());
    assert_eq!(d.status()["playlist_count"], 2);
    assert_eq!(d.status()["playlist_index"], 1);
    assert_eq!(d.status()["playlist_active"], false);
    d.shutdown();
}

#[test]
fn stale_shuffle_history_rebuilds_without_discarding_selected_source() {
    use glyphfall_windows_daemon::state::{History, Kind, SessionRecord, Store};
    let folder = FolderFixture::create("stale-history-media", 3);
    let root = FolderFixture::create("stale-history-state", 0);
    let store = Store::at(root.0.join("state")).unwrap();
    let source = folder.0.join("01.png").to_string_lossy().into_owned();
    let r = SessionRecord {
        source: source.clone(),
        settings: Settings::default(),
        manual: false,
        playlist: true,
        minutes: 2,
        history: History {
            order: vec![1, 99, 0],
            position: 0,
            files: ["no-longer-present.png", "01.png", "02.png"]
                .map(str::to_owned)
                .to_vec(),
        },
    };
    store.write(Kind::Session, &r.encode()).unwrap();
    let (mut d, _) = fixture();
    d.load_startup(store.clone(), true, &mut || 0);
    assert_eq!(d.status()["pending"], source);
    d.engine.commits = true;
    pump(&mut d, 1);
    let recovered = SessionRecord::decode(&store.read(Kind::Session).unwrap().unwrap()).unwrap();
    assert_eq!(recovered.source, source);
    assert_eq!(recovered.history.files, ["00.png", "01.png", "02.png"]);
    assert_eq!(recovered.history.position, 0);
    assert_eq!(recovered.history.order[0], 1);
    assert!(recovered.history.order.iter().all(|&i| i < 3));
    d.shutdown();
}

#[test]
fn policy_stop_freezes_rotation_and_manual_resume_does_not_override_it() {
    let folder = FolderFixture::create("policy-unload", 3);
    let (mut d, tr) = fixture();
    d.engine.commits = true;
    cmd_at(
        &mut d,
        &tr,
        "folder",
        &["playlist", folder.path(), "--interval-minutes", "1"],
        0,
    );
    pump(&mut d, 0);
    assert_eq!(d.engine.started.len(), 1);
    d.engine.policy = Some(Decision {
        paused: true,
        unload: true,
        fps_cap: 24,
        reason: "Stopped · Battery saver".into(),
    });
    pump(&mut d, 20);
    let status = d.status();
    assert_eq!(status["paused"], true);
    assert_eq!(status["manual_paused"], false);
    assert_eq!(status["unloaded"], true);
    assert_eq!(status["fps_cap"], 24);
    assert_eq!(status["reason"], "Stopped · Battery saver");
    assert!(d.engine.sampled.last().unwrap().unload);
    cmd_at(&mut d, &tr, "manual-pause", &["pause"], 30);
    cmd_at(&mut d, &tr, "manual-resume", &["resume"], 40);
    assert_eq!(d.status()["paused"], true);
    assert_eq!(d.status()["manual_paused"], false);
    pump(&mut d, 99);
    assert_eq!(d.engine.started.len(), 1);
    d.engine.policy = None;
    pump(&mut d, 100);
    pump(&mut d, 139);
    assert_eq!(d.engine.started.len(), 1);
    pump(&mut d, 140);
    assert_eq!(d.engine.started.len(), 2);
    d.shutdown();
}

struct TestTray {
    actions: VecDeque<&'static str>,
    statuses: Vec<Value>,
    trace: Trace,
}
impl glyphfall_windows_daemon::TrayPort for TestTray {
    fn take_command(&mut self) -> Option<&'static str> {
        let item = self.actions.pop_front();
        self.trace.borrow_mut().push(format!("take {item:?}"));
        item
    }
    fn update(&mut self, status: &Value) {
        self.statuses.push(status.clone());
        self.trace.borrow_mut().push("tray publish".into());
    }
}

#[test]
fn tray_actions_share_daemon_semantics_and_precede_status_and_render() {
    use glyphfall_windows_daemon::run_with_tray;
    let (mut daemon, trace) = fixture();
    let mut tray = TestTray {
        actions: ["pause", "status", "resume", "retry", "stop", "next"].into(),
        statuses: vec![],
        trace: trace.clone(),
    };
    let now = Cell::new(0);
    let accepts = Cell::new(0);
    let local = Rc::new(RefCell::new(vec![]));
    run_with_tray(&mut daemon, || now.get(), || {
        now.set(now.get() + 250_000_000);
        accepts.set(accepts.get() + 1);
        Ok(None)
    }, || false, &mut tray, || RecordingPeer {
        label:"tray", trace:trace.clone(), replies:local.clone()
    }).unwrap();

    assert_eq!(accepts.get(), 4);
    assert_eq!(daemon.engine.stops, 1);
    assert_eq!(tray.actions, ["next"]);
    assert_eq!(local.borrow().len(), 4, "one reply per recognized action");
    assert_eq!(tray.statuses.len(), 3);
    assert_eq!(tray.statuses[0]["manual_paused"], true);
    assert_eq!(tray.statuses[1]["manual_paused"], false);
    assert_eq!(tray.statuses[2]["host_error"], "mock host");
    assert_eq!(tray.statuses[0]["playlist_count"], 0);
    let trace = trace.borrow();
    let reply = trace.iter().position(|e| e == "reply tray").unwrap();
    let publish = trace.iter().position(|e| e == "tray publish").unwrap();
    let paint = trace.iter().position(|e| e.starts_with("tick")).unwrap();
    assert!(reply < publish && publish < paint);
    assert_eq!(trace.iter().filter(|e| *e == "retry").count(), 1);
    assert_eq!(trace.last().unwrap(), "hide");
}

#[test]
fn tray_path_keeps_cleanup_on_dispatch_failure() {
    use glyphfall_windows_daemon::run_with_tray;
    let (mut daemon, trace) = fixture();
    daemon.engine.wait_failure = true;
    let mut tray = TestTray { actions: ["pause", "stop"].into(), statuses:vec![], trace:trace.clone() };
    let result = run_with_tray(&mut daemon, || 0, || {
        panic!("must not accept after a host failure")
    }, || false, &mut tray, || peer(&trace, "tray").0);
    assert_eq!(result.unwrap_err(), "host wait failed");
    assert_eq!(daemon.engine.stops, 1);
    assert_eq!(tray.actions, ["stop"]);
}

#[test]
fn tray_playlist_navigation_is_interactive_and_idle_wait_is_bounded() {
    use glyphfall_windows_daemon::run_with_tray;
    let f = FolderFixture::create("tray-playlist", 3);
    let (mut d, tr) = fixture();
    d.engine.commits = true;
    cmd_at(&mut d, &tr, "start", &["playlist", f.path()], 0);
    pump(&mut d, 0);
    let selected = d.status()["outputs"][0]["source"].clone();
    d.engine.tick_delay = Some(1000);
    tr.borrow_mut().clear();

    let mut tray = TestTray {
        actions: ["next", "prev", "stop"].into(),
        statuses: vec![],
        trace: tr.clone(),
    };
    let clock = Cell::new(0);
    run_with_tray(&mut d, || clock.get(), || {
        clock.set(clock.get() + 250_000_000);
        Ok(None)
    }, || false, &mut tray, || peer(&tr, "tray").0).unwrap();
    assert_eq!(d.status()["outputs"][0]["source"], selected);
    assert_eq!(d.engine.started.iter().map(|r| r.2).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(tray.statuses[0]["playlist_count"], 3);
    let wait = tr.borrow().iter().filter(|x| x.starts_with("wait")).cloned().collect::<Vec<_>>();
    assert_eq!(wait, ["wait 500", "wait 250"]);
}
