// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_policy_recovery::{Action, Policy};
use glyphfall_windows_daemon::power::{
    Monitor, Profile, Signals, Update, POWER_SETTING, RESUME_AUTOMATIC, RESUME_SUSPEND,
    SESSION_DISPLAY_GUID, SESSION_LOCK, SESSION_UNLOCK, SUSPEND,
};
use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};
const S: i64 = 1_000_000_000;

#[test]
fn power_event_priority_fps_and_failed_sample() {
    let mut m = Monitor::default();
    let mut s = Signals::default();
    let policy = Policy {
        battery: Action::Stop,
        saver: Action::Pause,
        battery_fps: 23,
        ..Policy::default()
    };
    let d = m.evaluate(
        0,
        false,
        s,
        || Some((0, 1)),
        || Update::Replace(policy.clone()),
    );
    assert_eq!(d.reason, "Stopped · On battery");
    assert_eq!(d.fps_cap, 23);
    assert!(d.paused && d.unload);
    s.session(SESSION_LOCK);
    let d = m.evaluate(1, false, s, || None, || Update::Keep);
    assert_eq!(d.reason, "Stopped · On battery"); // last good battery sample still applies
    s.power(SUSPEND, None);
    let d = m.evaluate(2, false, s, || Some((1, 0)), || Update::Keep);
    assert_eq!(d.reason, "Paused · Workstation locked");
    assert!(!d.unload);
    s.session(SESSION_UNLOCK);
    let d = m.evaluate(3, false, s, || None, || Update::Keep);
    assert_eq!(d.reason, "Paused · System suspended");
    s.power(RESUME_SUSPEND, None);
    let d = m.evaluate(4, false, s, || Some((255, 1)), || Update::Keep);
    assert_eq!(d.reason, "Paused · Battery saver");
    assert_eq!(d.fps_cap, 0);
    s.power(RESUME_AUTOMATIC, None);
    let d = m.evaluate(5, true, s, || Some((1, 0)), || Update::Keep);
    assert_eq!(d.reason, "Paused · Manual pause");
    let d = m.evaluate(6, false, s, || Some((1, 0)), || Update::Keep);
    assert!(!d.paused && !d.unload);
}
#[test]
fn display_packet_and_cache_are_bounded_and_event_driven() {
    let mut m = Monitor::default();
    let mut s = Signals::default();
    let reads = Cell::new(0);
    let loads = Cell::new(0);
    let sample = || {
        reads.set(reads.get() + 1);
        Some((1, 0))
    };
    let cfg = || {
        loads.set(loads.get() + 1);
        Update::Keep
    };
    m.evaluate(0, false, s, sample, cfg);
    m.evaluate(S - 1, false, s, sample, cfg);
    assert_eq!((reads.get(), loads.get()), (1, 1));
    let mut payload = [0u8; 24];
    payload[..16].copy_from_slice(&SESSION_DISPLAY_GUID);
    payload[16] = 4;
    s.power(POWER_SETTING, Some(&payload[..23]));
    assert!(!m.evaluate(S - 1, false, s, sample, cfg).paused);
    payload[16] = 3;
    s.power(POWER_SETTING, Some(&payload));
    assert!(!m.evaluate(S - 1, false, s, sample, cfg).paused);
    payload[16] = 4;
    s.power(POWER_SETTING, Some(&payload));
    assert_eq!(
        m.evaluate(S - 1, false, s, sample, cfg).reason,
        "Paused · Display off"
    );
    payload[20] = 2;
    s.power(POWER_SETTING, Some(&payload));
    assert!(!m.evaluate(S - 1, false, s, sample, cfg).paused);
    m.evaluate(2 * S, false, s, sample, cfg);
    assert_eq!((reads.get(), loads.get()), (6, 2));
    m.evaluate(2 * S + 1, true, s, sample, cfg);
    assert_eq!((reads.get(), loads.get()), (7, 2));
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn profile_is_bounded_and_last_good_survives_invalid_reloads() {
    let t = Temp(std::env::temp_dir().join(format!("gf-app-power-profile-{}", std::process::id())));
    fs::create_dir(&t.0).unwrap();
    let file = t.0.join("performance.json");
    let mut source = Profile::new(file.clone());
    let mut m = Monitor::default();
    assert_eq!(
        m.evaluate(
            0,
            false,
            Signals::default(),
            || Some((0, 0)),
            || source.poll()
        )
        .reason,
        "Paused · On battery"
    );
    let write = |content: &[u8], epoch: u64| {
        fs::write(&file, content).unwrap();
        fs::OpenOptions::new().write(true).open(&file)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(epoch)))
            .unwrap();
    };
    write(br#"{"battery":2,"batteryFps":12}"#, 1251);
    let d = m.evaluate(
        2 * S,
        false,
        Signals::default(),
        || Some((0, 0)),
        || source.poll(),
    );
    assert!(d.unload);
    assert_eq!(d.fps_cap, 12);
    write(b"broken", 1252);
    assert!(
        m.evaluate(
            4 * S,
            false,
            Signals::default(),
            || Some((0, 0)),
            || source.poll()
        )
        .unload
    );
    write(&vec![b' '; 65537], 1253);
    assert!(
        m.evaluate(
            6 * S,
            false,
            Signals::default(),
            || Some((0, 0)),
            || source.poll()
        )
        .unload
    );
    assert_eq!(fs::metadata(&file).unwrap().len(), 65537);
    fs::remove_file(file).unwrap();
    let d = m.evaluate(
        8 * S,
        false,
        Signals::default(),
        || Some((0, 0)),
        || source.poll(),
    );
    assert!(!d.unload && d.paused);
    assert_eq!(d.fps_cap, 0);
}
