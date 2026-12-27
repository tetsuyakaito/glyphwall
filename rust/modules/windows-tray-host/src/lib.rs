// SPDX-License-Identifier: GPL-3.0-or-later
//! Selector/side-effect adapter shared by native Windows and mocked tests.
//! No other workspace component starts this crate's tray.

use glyphfall_windows_tray_policy::{needs_picker_launch, Route};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{notify_picker, WindowsTray};
pub use glyphfall_windows_tray_policy::{DaemonTick, Mode, Status};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Notice {
    Show,
    Exit { wait: bool },
}

pub trait RouteHost {
    fn notify_picker(&mut self, notice: Notice) -> bool;
    fn launch_picker(&mut self);
    fn enqueue(&mut self, command: &'static str);
    fn wake_owner(&mut self);
}

/// Closing the picker is attempted before queueing stop, even if notification
/// or the wait fails. Never run with the tray-state lock held.
pub fn route(host: &mut impl RouteHost, action: Route) {
    match action {
        Route::None => {}
        Route::OpenPicker => {
            if needs_picker_launch(host.notify_picker(Notice::Show)) {
                host.launch_picker();
            }
        }
        Route::Queue { command, close_picker } => {
            if let Some(wait) = close_picker {
                host.notify_picker(Notice::Exit { wait });
            }
            host.enqueue(command);
            host.wake_owner();
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IconState {
    installed: bool,
}

pub trait IconHost {
    /// Returns true only for this session's retained mutex ownership.
    fn own_icon(&mut self) -> bool;
    fn add_or_modify(&mut self, modification: bool) -> bool;
    fn delete_icon(&mut self);
    fn set_retry(&mut self, milliseconds: Option<u32>);
}

impl IconState {
    /// Explorer discarded its registration, but this process still owns the
    /// per-session mutex; publication must use ADD, not MODIFY.
    pub fn taskbar_created(&mut self) {
        self.installed = false;
    }

    pub fn publish(&mut self, host: &mut impl IconHost) {
        if !host.own_icon() {
            host.set_retry(Some(1000));
            return;
        }
        self.installed = host.add_or_modify(self.installed);
        host.set_retry(if self.installed { None } else { Some(2000) });
    }

    pub fn finish(&mut self, host: &mut impl IconHost) {
        if self.installed {
            host.delete_icon();
            self.installed = false;
        }
        host.set_retry(None);
    }
}
