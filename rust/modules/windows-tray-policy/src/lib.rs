// SPDX-License-Identifier: GPL-3.0-or-later
//! Portable policy from pinned platform/tray.cpp and src/daemon.cpp.
//! This module does not open a window, install an icon, or perform IPC.

use std::{collections::VecDeque, time::Duration};

pub const REFERENCE: &str = "0f116dcf5f874911bbeea8f7b94891472deda453";
pub const MAX_TOOLTIP_INPUT_BYTES: usize = 128;
pub const MAX_SHELL_TOOLTIP_UNITS: usize = 127;
pub const DEFAULT_MENU_ITEM: u32 = 1;
pub const REFRESH_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Daemon,
    PickerOnly,
}

/// Inputs are already extracted from the daemon JSON. Missing status fields
/// default to empty views, false booleans and zero, as in the original.
#[derive(Clone, Copy, Debug, Default)]
pub struct Status<'a> {
    pub reason: &'a [u8],
    pub host_error: &'a [u8],
    pub last_error: &'a [u8],
    pub manual_paused: bool,
    pub paused: bool,
    pub playlist_count: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemKind {
    DisabledLabel,
    Enabled,
    Grayed,
    Separator,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Item {
    pub id: u32,
    pub kind: ItemKind,
    /// Visible UTF-16 label, without a terminating NUL.
    pub text: Vec<u16>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Menu {
    pub items: Vec<Item>,
    pause_action: &'static str,
    mode: Mode,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    None,
    /// Notify show without waiting, then launch the sibling picker only if notification failed.
    OpenPicker,
    /// The caller must notify the picker before enqueuing this action, when
    /// close_picker is Some. The inner bool controls waiting for picker exit.
    Queue { command: &'static str, close_picker: Option<bool> },
}

impl Menu {
    /// Route the Win32 menu's returned command ID (0 when dismissed).
    /// Disabled/hidden item IDs are not produced by the OS popup. This mirrors
    /// the original branch if an ID is nevertheless supplied by a test.
    pub fn route(&self, choice: u32) -> Route {
        match choice {
            1 => Route::OpenPicker,
            2..=6 => Route::Queue {
                command: match choice {
                    2 => "prev",
                    3 => "next",
                    4 => self.pause_action,
                    5 => "retry",
                    _ => "stop",
                },
                close_picker: (choice == 6).then_some(self.mode == Mode::Daemon),
            },
            _ => Route::None,
        }
    }
}

pub fn needs_picker_launch(show_notification_succeeded: bool) -> bool {
    !show_notification_succeeded
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PickerFallback {
    Keep,
    Create,
    Drop,
}

/// gui/main.cpp: the picker owns an offline fallback only while minimized
/// and disconnected. Creation is followed by update with an empty status.
pub fn picker_fallback(minimized: bool, daemon_online: bool, exists: bool) -> PickerFallback {
    match (minimized && !daemon_online, exists) {
        (true, false) => PickerFallback::Create,
        (false, true) => PickerFallback::Drop,
        _ => PickerFallback::Keep,
    }
}

pub struct Tray {
    mode: Mode,
    label: Vec<u16>,
    manual_paused: bool,
    navigate: bool,
    retry: bool,
    commands: VecDeque<&'static str>,
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn c_text(s: &[u16]) -> &[u16] {
    &s[..s.iter().position(|&u| u == 0).unwrap_or(s.len())]
}

impl Tray {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            label: Vec::new(),
            manual_paused: false,
            navigate: false,
            retry: false,
            commands: VecDeque::new(),
        }
    }

    /// Returns whether the text changed; only then should an attached tray
    /// window be posted a refresh. Status flags update even if text doesn't.
    /// The converter is the platform's CP_UTF8 equivalent, supplied with
    /// at most 128 bytes (possibly ending in an incomplete sequence).
    pub fn update(&mut self, status: Status<'_>, mut to_utf16: impl FnMut(&[u8]) -> Vec<u16>) -> bool {
        let mut reason = status.reason;
        if reason.is_empty() {
            reason = if status.paused { b"Paused" } else { b"Running" };
        }
        if self.mode == Mode::PickerOnly {
            reason = b"Picker only";
        }
        let note = if status.host_error.is_empty() { status.last_error } else { status.host_error };
        fn prefix(input: &[u8]) -> &[u8] {
            &input[..input.len().min(MAX_TOOLTIP_INPUT_BYTES)]
        }
        let mut label = utf16("Glyphfall · ");
        label.extend(to_utf16(prefix(reason)));
        if !note.is_empty() {
            label.extend(utf16(" · "));
            label.extend(to_utf16(prefix(note)));
        }
        self.manual_paused = status.manual_paused;
        self.navigate = status.playlist_count > 1;
        self.retry = !status.host_error.is_empty();
        if label == self.label {
            false
        } else {
            self.label = label;
            true
        }
    }

    /// The OS adapter appends the NUL to its fixed-size tooltip buffer.
    pub fn shell_tooltip(&self) -> Vec<u16> {
        if self.label.is_empty() {
            return utf16("Glyphfall");
        }
        c_text(&self.label).iter().take(MAX_SHELL_TOOLTIP_UNITS).copied().collect()
    }

    /// Snapshot once when opening the menu. Even if the live status changes
    /// while the shell's modal menu is visible, item 4 uses this snapshot.
    pub fn menu(&self) -> Menu {
        use ItemKind::*;
        let mut items = vec![Item { id: 0, kind: DisabledLabel, text: c_text(&self.label).to_vec() }];
        let mut item = |id, kind, text| items.push(Item { id, kind, text: utf16(text) });
        item(1, Enabled, "Open Glyphfall");
        let mut pause_action = "";
        if self.mode == Mode::Daemon {
            let navigation = if self.navigate { Enabled } else { Grayed };
            item(2, navigation, "Previous");
            item(3, navigation, "Next");
            if self.manual_paused {
                item(4, Enabled, "Resume");
                pause_action = "resume";
            } else {
                item(4, Enabled, "Pause");
                pause_action = "pause";
            }
            if self.retry {
                item(5, Enabled, "Retry desktop attachment");
            }
        }
        item(0, Separator, "");
        item(6, Enabled, "Exit Glyphfall");
        Menu { items, pause_action, mode: self.mode }
    }

    /// The window thread enqueues once, after optional picker notification,
    /// then posts a wake to the daemon. Do not hold the caller's tray mutex
    /// while waiting for picker exit.
    pub fn enqueue(&mut self, command: &'static str) {
        self.commands.push_back(command);
    }

    pub fn take_command(&mut self) -> Option<&'static str> {
        self.commands.pop_front()
    }
}

#[derive(Default)]
pub struct DaemonTick {
    due: Duration,
}

impl DaemonTick {
    /// Consume at most one queued command before every optionally due
    /// status publication. The deadline uses a fresh sample after publishing,
    /// matching the original in case obtaining status is slow.
    pub fn run(
        &mut self,
        tray: &mut Tray,
        mut clock: impl FnMut() -> Duration,
        mut apply_command: impl FnMut(&'static str),
        mut publish: impl FnMut(&mut Tray),
    ) {
        if let Some(action) = tray.take_command() {
            if !action.is_empty() {
                apply_command(action);
            }
        }
        if clock() >= self.due {
            publish(tray);
            self.due = clock().saturating_add(REFRESH_INTERVAL);
        }
    }
}
