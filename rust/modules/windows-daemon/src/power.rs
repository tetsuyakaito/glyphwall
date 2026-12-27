// SPDX-License-Identifier: GPL-3.0-or-later
//! Read-only power and interactive-session input; existing policy owns precedence.
use crate::Stamp;
use glyphfall_policy_recovery::{decide, parse_policy_json, Conditions, Decision, Policy};
use std::{fs, io::Read, path::PathBuf, time::SystemTime};
pub mod desktop;
#[cfg(windows)]
pub mod win;

const SECOND: Stamp = 1_000_000_000;
const FOREGROUND_DELAY: Stamp = 150_000_000;
const MAX_PROFILE: u64 = 64 * 1024;
pub const SESSION_LOCK: u32 = 7;
pub const SESSION_UNLOCK: u32 = 8;
pub const SUSPEND: u32 = 4;
pub const RESUME_SUSPEND: u32 = 7;
pub const RESUME_AUTOMATIC: u32 = 18;
pub const POWER_SETTING: u32 = 32787;
/// In-memory Win32 GUID layout for GUID_SESSION_DISPLAY_STATUS (x64 little-endian).
pub const SESSION_DISPLAY_GUID: [u8; 16] = [
    0x0e, 0xc2, 0x84, 0x2b, 0x23, 0xad, 0xdf, 0x4d, 0x93, 0xdb, 0x05, 0xff, 0xbd, 0x7e, 0xfc, 0xa5,
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Signals {
    pub locked: bool,
    pub suspended: bool,
    pub display_off: bool,
    sequence: u64,
    foreground: Option<Stamp>,
}
impl Signals {
    /// A fresh foreground event postpones the scheduled sample, but not an
    /// urgent session/power/manual or profile refresh.
    pub fn foreground(&mut self, now: Stamp) {
        self.foreground = Some(now.saturating_add(FOREGROUND_DELAY));
    }
    pub fn session(&mut self, event: u32) {
        if matches!(event, SESSION_LOCK | SESSION_UNLOCK) {
            self.locked = event == SESSION_LOCK;
        }
        self.sequence = self.sequence.wrapping_add(1);
    }
    pub fn power(&mut self, event: u32, packet: Option<&[u8]>) {
        if event == SUSPEND {
            self.suspended = true;
        }
        if matches!(event, RESUME_SUSPEND | RESUME_AUTOMATIC) {
            self.suspended = false;
        }
        if event == POWER_SETTING {
            if let Some(p) = packet.filter(|p| {
                p.len() >= 24 && p[..16] == SESSION_DISPLAY_GUID && p[16..20] == [4, 0, 0, 0]
            }) {
                self.display_off = p[20] == 0;
            }
        }
        self.sequence = self.sequence.wrapping_add(1);
    }
}
pub enum Update {
    Keep,
    Default,
    Replace(Policy),
}
pub struct Profile {
    file: PathBuf,
    loaded: Option<SystemTime>,
}
impl Profile {
    pub fn new(file: PathBuf) -> Self {
        Self { file, loaded: None }
    }
    /// Read only the application-managed profile. Invalid or inaccessible edits
    /// keep the last valid snapshot; no changes are written to disk.
    pub fn poll(&mut self) -> Update {
        let meta = match fs::symlink_metadata(&self.file) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.loaded = None;
                return Update::Default;
            }
            Err(_) => return Update::Keep,
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Update::Keep;
            }
        }
        if !meta.is_file() || meta.len() > MAX_PROFILE {
            return Update::Keep;
        }
        let Ok(stamp) = meta.modified() else {
            return Update::Keep;
        };
        if self.loaded == Some(stamp) {
            return Update::Keep;
        }
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
            options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
            let Ok(f) = options.open(&self.file) else {
                return Update::Keep;
            };
            if f.metadata()
                .map_or(true, |m| !m.is_file() || m.file_attributes() & 0x400 != 0)
            {
                return Update::Keep;
            }
            return self.read_profile(f, stamp);
        }
        #[cfg(not(windows))]
        {
            let Ok(f) = options.open(&self.file) else {
                return Update::Keep;
            };
            self.read_profile(f, stamp)
        }
    }
    fn read_profile(&mut self, f: fs::File, stamp: SystemTime) -> Update {
        let mut contents = String::new();
        if f.take(MAX_PROFILE + 1)
            .read_to_string(&mut contents)
            .is_err()
            || contents.len() as u64 > MAX_PROFILE
        {
            return Update::Keep;
        }
        let Ok(policy) = parse_policy_json(&contents) else {
            return Update::Keep;
        };
        self.loaded = Some(stamp);
        Update::Replace(policy)
    }
}

pub fn manual_decision(manual: bool) -> Decision {
    Decision {
        paused: manual,
        unload: false,
        fps_cap: 0,
        reason: if manual {
            "Paused · Manual pause".into()
        } else {
            String::new()
        },
    }
}
pub struct Monitor {
    policy: Policy,
    conditions: Conditions,
    decision: Decision,
    manual: bool,
    sequence: Option<u64>,
    next: Stamp,
    foreground: Option<Stamp>,
    profile_at: Stamp,
}
impl Default for Monitor {
    fn default() -> Self {
        Self {
            policy: Policy::default(),
            conditions: Conditions::default(),
            decision: manual_decision(false),
            manual: false,
            sequence: None,
            next: 0,
            foreground: None,
            profile_at: 0,
        }
    }
}
impl Monitor {
    /// The power sample is the ACLineStatus and SystemStatusFlag pair. Failed
    /// reads preserve the last sample; 255 (unknown AC) isn't treated as battery,
    /// matching the reference. This headless entry point collects no desktop snapshot.
    pub fn evaluate(
        &mut self,
        now: Stamp,
        manual: bool,
        signals: Signals,
        power: impl FnMut() -> Option<(u8, u8)>,
        profile: impl FnMut() -> Update,
    ) -> Decision {
        self.evaluate_with_desktop(now, manual, signals, power, profile, |_| {
            desktop::Snapshot::default()
        })
    }

    pub fn evaluate_with_desktop(
        &mut self,
        now: Stamp,
        manual: bool,
        signals: Signals,
        mut power: impl FnMut() -> Option<(u8, u8)>,
        mut profile: impl FnMut() -> Update,
        mut survey: impl FnMut(&Policy) -> desktop::Snapshot,
    ) -> Decision {
        if self.foreground != signals.foreground {
            self.foreground = signals.foreground;
            if let Some(deadline) = self.foreground {
                self.next = deadline;
            }
        }
        if self.sequence == Some(signals.sequence)
            && self.manual == manual
            && now < self.next
            && now < self.profile_at
        {
            return self.decision.clone();
        }
        if now >= self.profile_at {
            match profile() {
                Update::Keep => {}
                Update::Default => self.policy = Policy::default(),
                Update::Replace(p) => self.policy = p,
            }
            self.profile_at = now.saturating_add(2 * SECOND);
        }
        if let Some((ac, saver)) = power() {
            self.conditions.battery = ac == 0;
            self.conditions.saver = saver == 1;
        }
        self.conditions.locked = signals.locked;
        self.conditions.suspended = signals.suspended;
        self.conditions.display_off = signals.display_off;
        if !(signals.locked || signals.suspended || signals.display_off) {
            let desktop = survey(&self.policy);
            self.conditions.apps = desktop.apps;
            self.conditions.covered = desktop.covered;
        }
        self.manual = manual;
        self.sequence = Some(signals.sequence);
        self.next = now.saturating_add(SECOND);
        self.decision = decide(&self.policy, &self.conditions, manual);
        self.decision.clone()
    }
}
