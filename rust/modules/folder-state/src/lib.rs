// SPDX-License-Identifier: GPL-3.0-or-later
//! Picker history load and restore-selection behavior from gui/FolderState.cpp.
use serde::Serialize;
use serde_json::Value;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub mod restore;

pub const MAX_HISTORY_READ: u64 = 65_536;
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct FolderState {
    pub directory: String,
    pub selected: String,
}

impl FolderState {
    pub fn load(path: &Path, qt_absolute: impl Fn(&str) -> bool) -> Self {
        let Ok(file) = File::open(path) else {
            return Self::default();
        };
        Self::read(file, qt_absolute).unwrap_or_default()
    }
    pub fn read(input: impl Read, qt_absolute: impl Fn(&str) -> bool) -> io::Result<Self> {
        let mut bytes = Vec::new();
        input.take(MAX_HISTORY_READ).read_to_end(&mut bytes)?;
        Ok(Self::decode(&bytes, qt_absolute))
    }
    pub fn decode(bytes: &[u8], qt_absolute: impl Fn(&str) -> bool) -> Self {
        let take = bytes.len().min(MAX_HISTORY_READ as usize);
        let bytes = &bytes[..take];
        let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
            return Self::default();
        };
        let directory = value.get("directory").and_then(Value::as_str).unwrap_or("");
        if !qt_absolute(directory) {
            return Self::default();
        }
        let selected = value.get("selected").and_then(Value::as_str).unwrap_or("");
        Self {
            directory: directory.into(),
            selected: selected.into(),
        }
    }
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("serializing only valid Rust strings")
    }
}

/// On Linux, QDir also recognizes Qt Resource paths starting ':' as absolute.
/// The GUI must still use its QFileInfo dir/readability check during restore.
pub fn qt_absolute_linux(s: &str) -> bool {
    s.starts_with(['/', ':'])
}

/// Select what to open on the first status callback. Directory availability is
/// supplied by the GUI because the C++ code uses QFileInfo/Qt resources.
/// File access has not begun if restore is disabled or the user picked a folder.
pub fn select(
    restore: bool,
    library_folder: &str,
    current_count: i32,
    playing: FolderState,
    recent: impl FnOnce() -> FolderState,
    saved: impl FnOnce() -> FolderState,
    readable_absolute_directory: impl Fn(&str) -> bool,
) -> Option<FolderState> {
    if !restore::can_start(restore, !library_folder.is_empty(), current_count) {
        return None;
    }
    use restore::{Candidate, Decision};
    let mut recent = recent();
    let saved = saved();
    let check = |state: &FolderState| {
        !state.directory.is_empty() && readable_absolute_directory(&state.directory)
    };
    let decision = restore::choose(
        recent.directory == playing.directory,
        !playing.selected.is_empty(),
        |candidate| match candidate {
            Candidate::Recent => check(&recent),
            Candidate::Playing => check(&playing),
            Candidate::Saved => check(&saved),
        },
    );
    match decision {
        Decision::None => None,
        Decision::Recent => Some(recent),
        Decision::Playing => Some(playing),
        Decision::Saved => Some(saved),
        Decision::RecentWithPlayingSelection => {
            recent.selected = playing.selected;
            Some(recent)
        }
    }
}
