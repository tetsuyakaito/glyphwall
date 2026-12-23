// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_playlist::Playlist;
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}
fn field<'a>(data: &'a Value, name: &str) -> Result<&'a str, String> {
    let object = data.as_object().ok_or_else(|| {
        format!(
            "[json.exception.type_error.304] cannot use at() with {}",
            kind(data)
        )
    })?;
    let member = object
        .get(name)
        .ok_or_else(|| format!("[json.exception.out_of_range.403] key '{name}' not found"))?;
    member.as_str().ok_or_else(|| {
        format!(
            "[json.exception.type_error.302] type must be string, but is {}",
            kind(member)
        )
    })
}
pub(super) fn restore(path: &Path, deck: &mut Playlist) -> Result<(), String> {
    let Ok(file) = File::open(path) else {
        return Ok(());
    };
    let value = serde_json::from_reader(file).map_err(|e| e.to_string())?;
    deck.open(Path::new(field(&value, "directory")?))?;
    deck.restore_selection(Path::new(field(&value, "selected")?));
    Ok(())
}
struct TempFile {
    path: PathBuf,
    committed: bool,
}
impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}
pub(super) fn save(path: &Path, deck: &Playlist) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or("Playlist state path has no parent directory")?;
    if !parent.as_os_str().is_empty() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}", std::process::id()));
    let temp = PathBuf::from(name);
    // Don't follow an existing same-name symlink or truncate another process's file.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)
        .map_err(|e| e.to_string())?;
    let mut guard = TempFile {
        path: temp,
        committed: false,
    };
    let selected = deck.selected().ok_or("No selected wallpaper in playlist")?;
    let json = json!({"directory":deck.directory(), "selected":selected});
    serde_json::to_writer(&mut file, &json).map_err(|e| e.to_string())?;
    file.write_all(b"\n").map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    fs::rename(&guard.path, path).map_err(|e| e.to_string())?;
    guard.committed = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{symlink, PermissionsExt},
        time::{SystemTime, UNIX_EPOCH},
    };
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn writes_private_state_and_never_follows_a_preexisting_temp_symlink() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "glyphfall-playlist-state-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let dir = Fixture(root);
        let folder = dir.0.join("media");
        fs::create_dir(&folder).unwrap();
        let one = folder.join("one.png");
        let two = folder.join("two.png");
        fs::write(&one, b"fixture").unwrap();
        fs::write(&two, b"fixture").unwrap();
        let state = dir.0.join("playlist.json");
        let protected = dir.0.join("protected");
        fs::write(&protected, b"prior data").unwrap();
        let collision = dir.0.join(format!("playlist.json.{}", std::process::id()));
        symlink(&protected, &collision).unwrap();
        let mut deck = Playlist::default();
        deck.open_at(&two).unwrap();
        assert!(save(&state, &deck).is_err());
        assert_eq!(fs::read(&protected).unwrap(), b"prior data");
        assert!(fs::symlink_metadata(&collision)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(!state.exists());
        fs::remove_file(&collision).unwrap();
        save(&state, &deck).unwrap();
        assert_eq!(
            fs::metadata(&state).unwrap().permissions().mode() & 0o777,
            0o600
        );
        restore(&state, &mut deck).unwrap();
        assert_eq!(deck.selected(), Some(two.as_path()));
    }
}
