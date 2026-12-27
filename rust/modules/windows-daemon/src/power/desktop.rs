// SPDX-License-Identifier: GPL-3.0-or-later
//! One primary-monitor snapshot. No process inventory or image paths are retained.
use glyphfall_policy_recovery::{Application, Policy};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(any(windows, test))]
mod desktop_stack;
#[cfg(windows)]
pub mod win;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub fn intersection(self, rhs: Self) -> Option<Self> {
        let r = Self {
            left: self.left.max(rhs.left),
            top: self.top.max(rhs.top),
            right: self.right.min(rhs.right),
            bottom: self.bottom.min(rhs.bottom),
        };
        (r.left < r.right && r.top < r.bottom).then_some(r)
    }
}

#[derive(Default)]
pub struct Snapshot {
    pub covered: bool,
    pub apps: Vec<Application>,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Window {
    pub pid: u32,
    pub frame: Rect,
    pub focused: bool,
    pub zoomed: bool,
    pub caption: bool,
}
pub fn included_class(name: &str) -> bool {
    !matches!(
        name,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}
#[derive(Default)]
pub struct Apps(BTreeMap<u32, Application>);
impl Apps {
    /// Inputs have already passed Win32 visibility, ownership and shell filters.
    /// Returns true if this window can occlude the work area.
    pub fn window(&mut self, window: Window, primary: Rect) -> bool {
        let Some(intersection) = window.frame.intersection(primary) else {
            return false;
        };
        if window.pid == 0 {
            return false;
        }
        let fills = intersection == primary;
        let app = self.0.entry(window.pid).or_default();
        app.focused |= window.focused;
        app.fullscreen |= fills && !(window.zoomed && window.caption);
        app.maximized |= window.zoomed && (!fills || window.caption);
        true
    }

    pub fn background(&mut self, pid: u32, filename: String, path: String) {
        let app = self.0.entry(pid).or_default();
        app.filename = filename;
        app.path = path;
    }
    pub fn finish(self, covered: bool) -> Snapshot {
        Snapshot {
            covered,
            apps: self.0.into_values().collect(),
        }
    }
}

pub fn basename(value: &str) -> &str {
    value.rsplit(['/', '\\']).next().unwrap_or("")
}
pub fn wanted_names(policy: &Policy) -> BTreeSet<&str> {
    policy
        .rules
        .iter()
        .filter(|r| r.enabled)
        .map(|r| basename(&r.path))
        .collect()
}
/// Normalize ordinary Windows drive, share and relative paths without accessing
/// the filesystem. Prefix removal mirrors the reference's extended Win32 paths.
pub fn lexical_path(path: &str) -> String {
    let path = path.replace('/', "\\");
    let trailing = path.ends_with('\\');
    let (prefix, rest, rooted) = if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        (String::from(r"\\"), rest, true)
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        drive_or_root(rest)
    } else if let Some(rest) = path.strip_prefix(r"\\") {
        (String::from(r"\\"), rest, true)
    } else {
        drive_or_root(&path)
    };
    let protected = if prefix == r"\\" { 2 } else { 0 };
    let mut parts = Vec::new();
    let mut ending_dot = trailing;
    for p in rest.split('\\') {
        match p {
            "" => {}
            "." => ending_dot = true,
            ".." if parts.len() > protected && parts.last() != Some(&"..") => {
                parts.pop();
                ending_dot = true;
            }
            ".." if rooted => {}
            p => {
                parts.push(p);
                ending_dot = trailing;
            }
        }
    }
    if prefix.is_empty() && parts.is_empty() {
        return if path.is_empty() {
            String::new()
        } else {
            ".".into()
        };
    }
    let mut normalized = prefix;
    normalized.push_str(&parts.join("\\"));
    if ending_dot && parts.len() > protected && parts.last() != Some(&"..") {
        normalized.push('\\');
    }
    normalized
}
fn drive_or_root(path: &str) -> (String, &str, bool) {
    if path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic() {
        let rest = &path[2..];
        if let Some(rest) = rest.strip_prefix('\\') {
            (path[..3].to_owned(), rest, true)
        } else {
            (path[..2].to_owned(), rest, false)
        }
    } else if let Some(rest) = path.strip_prefix('\\') {
        (String::from("\\"), rest, true)
    } else {
        (String::new(), path, false)
    }
}

pub fn normalize_rules(mut policy: Policy, key: impl Fn(&str) -> String) -> Policy {
    for rule in &mut policy.rules {
        rule.path = key(if rule.filename_only {
            basename(&rule.path)
        } else {
            &rule.path
        });
        rule.enabled &= !rule.path.is_empty();
    }
    policy
}
