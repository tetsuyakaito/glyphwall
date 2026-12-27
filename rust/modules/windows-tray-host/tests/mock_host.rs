// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_tray_host::*;
use glyphfall_windows_tray_policy::{Route, Tray};

#[derive(Default)]
struct Mock {
    log: Vec<String>,
    own: bool,
    shell_ok: bool,
    notify_ok: bool,
    said: Vec<&'static str>,
}
impl RouteHost for Mock {
    fn notify_picker(&mut self, notice: Notice) -> bool {
        self.log.push(format!("{notice:?}"));
        self.notify_ok
    }
    fn launch_picker(&mut self) { self.log.push("launch".into()); }
    fn enqueue(&mut self, command: &'static str) {
        self.said.push(command);
        self.log.push(format!("queue {command}"));
    }
    fn wake_owner(&mut self) { self.log.push("wake".into()); }
}
impl IconHost for Mock {
    fn own_icon(&mut self) -> bool {
        self.log.push("owner".into());
        self.own
    }
    fn add_or_modify(&mut self, modification: bool) -> bool {
        self.log.push(if modification { "modify" } else { "add" }.into());
        self.shell_ok
    }
    fn delete_icon(&mut self) { self.log.push("delete".into()); }
    fn set_retry(&mut self, ms: Option<u32>) { self.log.push(format!("timer {ms:?}")); }
}

#[test]
fn picker_is_not_launched_if_activated() {
    let mut mock = Mock::default();
    route(&mut mock, Route::OpenPicker);
    mock.notify_ok = true;
    route(&mut mock, Route::OpenPicker);
    route(&mut mock, Route::None);
    assert_eq!(mock.log, ["Show", "launch", "Show"]);
}

#[test]
fn closes_before_queuing_even_on_failed_notify_and_never_waits_offline() {
    for (mode, wait) in [(Mode::Daemon, true), (Mode::PickerOnly, false)] {
        let mut mock = Mock::default();
        let tray = Tray::new(mode);
        route(&mut mock, tray.menu().route(6));
        let msg = format!("Exit {{ wait: {wait} }}");
        assert_eq!(mock.log, [&msg, "queue stop", "wake"]);
        assert_eq!(mock.said, ["stop"]);
    }
}

#[test]
fn status_actions_use_menu_snapshot_then_wake_once() {
    let mut mock = Mock::default();
    let mut tray = Tray::new(Mode::Daemon);
    let before = tray.menu();
    tray.update(Status { manual_paused: true, ..Status::default() }, |_| vec![]);
    route(&mut mock, before.route(4));
    route(&mut mock, tray.menu().route(4));
    assert_eq!(mock.log, ["queue pause", "wake", "queue resume", "wake"]);
    assert_eq!(mock.said, ["pause","resume"]);
}

#[test]
fn retries_ownership_and_failed_publication_at_distinct_delays() {
    let mut mock = Mock::default();
    let mut state = IconState::default();
    state.publish(&mut mock);
    mock.own = true;
    state.publish(&mut mock);
    mock.shell_ok = true;
    state.publish(&mut mock);
    state.publish(&mut mock);
    assert_eq!(mock.log, ["owner","timer Some(1000)",
        "owner","add","timer Some(2000)", "owner","add","timer None",
        "owner","modify","timer None"]);
}

#[test]
fn failed_modify_and_explorer_restart_force_add_and_shutdown_deletes_once() {
    let mut mock = Mock { own:true,shell_ok:true, ..Mock::default() };
    let mut state = IconState::default();
    state.publish(&mut mock);
    mock.shell_ok = false;
    state.publish(&mut mock);
    mock.shell_ok = true;
    state.publish(&mut mock);
    state.taskbar_created();
    state.publish(&mut mock);
    state.finish(&mut mock);
    state.finish(&mut mock);
    assert_eq!(mock.log, ["owner","add","timer None", "owner","modify","timer Some(2000)",
        "owner","add","timer None", "owner","add","timer None", "delete","timer None","timer None"]);
}
