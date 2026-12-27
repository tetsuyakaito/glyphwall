// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_policy_recovery::{decide, parse_policy_json, Application, Conditions, Policy};
use glyphfall_windows_daemon::power::{
    desktop::{
        included_class, lexical_path, normalize_rules, wanted_names, Apps, Rect, Snapshot, Window,
    },
    Monitor, Signals, Update, SESSION_LOCK, SESSION_UNLOCK,
};
use std::cell::Cell;

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}
fn w(pid: u32, frame: Rect, focused: bool, zoomed: bool, caption: bool) -> Window {
    Window {
        pid,
        frame,
        focused,
        zoomed,
        caption,
    }
}

#[test]
fn window_flags_are_unioned_for_each_pid_in_pid_order() {
    let monitor = rect(-40, -50, 40, 50);
    let mut a = Apps::default();
    assert!(a.window(w(11, rect(-47, -50, 52, 55), false, true, true), monitor));
    assert!(a.window(w(11, rect(20, 20, 30, 40), true, false, false), monitor));
    assert!(a.window(w(2, monitor, false, true, false), monitor));
    assert!(a.window(w(2, rect(0, 0, 30, 30), false, true, false), monitor));
    assert!(!a.window(w(20, rect(40, -50, 55, 0), true, true, true), monitor));
    assert!(!a.window(w(0, monitor, true, true, true), monitor));
    let s = a.finish(false);
    assert_eq!(s.apps.len(), 2);
    let [b, a] = &s.apps[..] else { panic!() };
    assert_eq!((b.focused, b.fullscreen, b.maximized), (false, true, true));
    assert_eq!((a.focused, a.fullscreen, a.maximized), (true, false, true));
    for name in [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
    ] {
        assert!(!included_class(name));
    }
    assert!(included_class("Worker"));
}

#[test]
fn rules_merge_background_and_window_flags_without_inventing_an_image_path() {
    let rules = normalize_rules(
        parse_policy_json(
            r#"{"rules":[
        {"enabled":true,"path":"c:/Apps/game.exe","filenameOnly":false,"when":1,"action":2},
        {"enabled":true,"path":"D:/Apps/music.exe","filenameOnly":true,"when":0,"action":1},
        {"enabled":false,"path":"else.exe","filenameOnly":true,"when":0,"action":1},
        {"enabled":true,"path":"C:/","filenameOnly":true,"when":0,"action":1}
    ]}"#,
        )
        .unwrap(),
        |path| lexical_path(path).to_uppercase(),
    );
    assert_eq!(
        wanted_names(&rules).into_iter().collect::<Vec<_>>(),
        ["GAME.EXE", "MUSIC.EXE"]
    );
    let mut a = Apps::default();
    let mon = rect(0, 0, 50, 50);
    a.window(w(1, rect(0, 0, 20, 20), true, false, false), mon);
    a.background(1, "GAME.EXE".into(), String::new()); // image access denied
    a.background(2, "MUSIC.EXE".into(), String::new()); // no visible window
    let d = decide(
        &rules,
        &Conditions {
            apps: a.finish(false).apps,
            ..Default::default()
        },
        false,
    );
    assert_eq!(d.reason, "Paused · Rule for MUSIC.EXE");
    assert!(!d.unload);
    let mut a = Apps::default();
    a.window(w(1, rect(0, 0, 20, 20), true, false, false), mon);
    a.background(1, "GAME.EXE".into(), "C:\\APPS\\GAME.EXE".into());
    a.background(2, "MUSIC.EXE".into(), String::new());
    let d = decide(
        &rules,
        &Conditions {
            apps: a.finish(false).apps,
            ..Default::default()
        },
        false,
    );
    assert_eq!(d.reason, "Stopped · Rule for GAME.EXE");
    assert!(d.unload);
}

#[test]
fn normalized_paths_cover_relative_drives_and_unc_without_filesystem_resolution() {
    let cases = [
        (
            r"\\?\UNC\host\share\apps\..\Game.exe",
            r"\\host\share\Game.exe",
        ),
        (r"\\?\C:\Apps\.\Game.exe", r"C:\Apps\Game.exe"),
        ("c://Games//Demo.exe", r"c:\Games\Demo.exe"),
        (r"\games\..\Media\demo.exe", r"\Media\demo.exe"),
        (r"C:..\Demo.exe", r"C:..\Demo.exe"),
        (r"..\games\..\Demo.exe", r"..\Demo.exe"),
        (r"", r""),
        (r"X:\..\Demo.exe", r"X:\Demo.exe"),
        (r"C:\FoO\Bar\..", r"C:\FoO\"),
    ];
    for (raw, normal) in cases {
        assert_eq!(lexical_path(raw), normal, "{raw}");
    }
}

#[test]
fn foreground_events_delay_periodic_sampling_while_system_events_override() {
    let count = Cell::new(0);
    let survey = |_: &Policy| {
        count.set(count.get() + 1);
        Snapshot {
            covered: true,
            ..Default::default()
        }
    };
    let mut m = Monitor::default();
    let mut s = Signals::default();
    let mut evaluate =
        |now, s| m.evaluate_with_desktop(now, false, s, || None, || Update::Keep, survey);
    assert_eq!(evaluate(0, s).reason, "Paused · Desktop covered");
    s.foreground(950_000_000);
    evaluate(1_000_000_000, s);
    assert_eq!(count.get(), 1);
    s.foreground(1_050_000_000);
    evaluate(1_100_000_000, s);
    assert_eq!(count.get(), 1);
    assert_eq!(
        evaluate(1_200_000_000, s).reason,
        "Paused · Desktop covered"
    );
    assert_eq!(count.get(), 2);
    s.foreground(1_250_000_000);
    s.session(SESSION_LOCK);
    assert_eq!(
        evaluate(1_250_000_000, s).reason,
        "Paused · Workstation locked"
    );
    assert_eq!(count.get(), 2);
    s.session(SESSION_UNLOCK);
    assert_eq!(
        evaluate(1_251_000_000, s).reason,
        "Paused · Desktop covered"
    );
    assert_eq!(count.get(), 3);
}

#[test]
fn lock_suppresses_survey_without_erasing_previous_rule_and_wake_resamples() {
    let count = Cell::new(0);
    let survey = |_: &Policy| {
        let n = count.get();
        count.set(n + 1);
        Snapshot {
            covered: false,
            apps: if n == 0 {
                vec![Application {
                    filename: "MOVIE.EXE".into(),
                    fullscreen: true,
                    ..Default::default()
                }]
            } else {
                Vec::new()
            },
        }
    };
    let p = parse_policy_json(r#"{"rules":[{"enabled":true,"path":"MOVIE.EXE","filenameOnly":true,"when":3,"action":2}]}"#).unwrap();
    let mut m = Monitor::default();
    let mut s = Signals::default();
    assert!(
        m.evaluate_with_desktop(0, false, s, || None, || Update::Replace(p.clone()), survey)
            .unload
    );
    s.session(SESSION_LOCK);
    assert!(
        m.evaluate_with_desktop(1, false, s, || None, || Update::Keep, survey)
            .unload
    );
    assert_eq!(count.get(), 1);
    s.session(SESSION_UNLOCK);
    let d = m.evaluate_with_desktop(2, false, s, || None, || Update::Keep, survey);
    assert!(!d.paused);
    assert!(!d.unload);
    assert_eq!(count.get(), 2);
}
