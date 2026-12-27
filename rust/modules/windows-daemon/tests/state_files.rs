// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_daemon::state::{History, Kind, SessionRecord, Store};
use glyphwall_settings::{Effect, Settings};
use serde_json::json;
use std::{fs, path::PathBuf};
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let p =
            std::env::temp_dir().join(format!("gf-private-files-{}-{label}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn state_is_compact_atomic_and_does_not_write_defaults() {
    let root = Temp::new("atomic");
    let dir = root.0.join("state");
    let store = Store::at(dir.clone()).unwrap();
    assert!(store.read(Kind::Session).unwrap().is_none());
    assert!(!dir.exists());
    let a = json!({"manual":false});
    let b = json!({"manual":true});
    store.write(Kind::Session, &a).unwrap();
    fs::write(dir.join("config.json"), b"leave original alone").unwrap();
    store.write(Kind::Session, &b).unwrap();
    assert_eq!(
        fs::read(dir.join("session.json")).unwrap(),
        b"{\"manual\":true}\n"
    );
    assert_eq!(store.read(Kind::Session).unwrap(), Some(b));
    assert_eq!(
        fs::read(dir.join("config.json")).unwrap(),
        b"leave original alone"
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(dir.join("session.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}
#[cfg(unix)]
#[test]
fn redirected_paths_are_rejected_without_falling_back_or_modifying_target() {
    use std::os::unix::fs::symlink;
    let root = Temp::new("redirect");
    let real = root.0.join("real");
    fs::create_dir(&real).unwrap();
    let link = root.0.join("alias");
    symlink(&real, &link).unwrap();
    let unsafe_store = Store::at(link).unwrap();
    assert!(unsafe_store.read(Kind::Session).is_err());
    assert!(unsafe_store.write(Kind::Session, &json!({})).is_err());
    let sentinel = real.join("protected.txt");
    fs::write(&sentinel, b"target").unwrap();
    symlink(&sentinel, real.join("session.json")).unwrap();
    let store = Store::at(real).unwrap();
    assert!(store.read(Kind::Session).is_err());
    assert!(store.write(Kind::Session, &json!({})).is_err());
    assert_eq!(fs::read(&sentinel).unwrap(), b"target");
}
#[test]
fn bounded_payload_and_strict_required_fields_leave_old_file() {
    let root = Temp::new("bounded");
    let store = Store::at(root.0.join("state")).unwrap();
    let original = json!({"small":true});
    store.write(Kind::Playlist, &original).unwrap();
    assert!(store
        .write(Kind::Playlist, &json!("z".repeat(4 * 1024 * 1024)))
        .is_err());
    assert_eq!(store.read(Kind::Playlist).unwrap(), Some(original));
    assert!(SessionRecord::decode(
        &json!({"source":"a","settings":{"cols":"auto"},"playlist":true,"manual":true,"minutes":1})
    )
    .is_err());
    assert!(SessionRecord::decode(
        &json!({"source":"a","settings":{},"playlist":true,"manual":true,"minutes":525601})
    )
    .is_err());
    let fallback=SessionRecord::decode(&json!({"source":"a","settings":{},"playlist":true,"manual":true,"minutes":1,"history":[0,"bad"]})).unwrap();
    assert_eq!(fallback.history, History::default());
    let s = Settings {
        effect: Effect::Wipe,
        cols: 91,
        mono: true,
        ..Default::default()
    };
    let r = SessionRecord {
        source: "C:\\Pictures\\月.png".into(),
        settings: s,
        manual: true,
        playlist: true,
        minutes: 1,
        history: History {
            order: vec![1, 0],
            position: 1,
            files: vec!["月.png".into(), "two.png".into()],
        },
    };
    assert_eq!(SessionRecord::decode(&r.encode()).unwrap(), r);
}
