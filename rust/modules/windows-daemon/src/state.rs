// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixed-name private daemon state. The injected directory is never chosen by IPC.
use glyphwall_settings::{integer, parse_config, serialize_settings, Settings};
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(windows)]
mod win;
const MAX_STATE: u64 = 4 * 1024 * 1024;
static TICKET: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Playlist,
    Session,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Playlist => "playlist.json",
            Self::Session => "session.json",
        }
    }
}

#[derive(Clone)]
pub struct Store {
    directory: PathBuf,
}
impl Store {
    /// An absolute application-owned or injected private directory.
    pub fn at(directory: PathBuf) -> Result<Self, String> {
        if !directory.is_absolute() {
            return Err("Expected absolute daemon state directory".into());
        }
        Ok(Self { directory })
    }
    pub fn read(&self, kind: Kind) -> Result<Option<Value>, String> {
        self.read_inner(kind).map_err(|e| e.to_string())
    }
    fn read_inner(&self, kind: Kind) -> io::Result<Option<Value>> {
        match check(&self.directory, true) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        }
        let path = self.directory.join(kind.name());
        match check(&path, false) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let f = options.open(&path)?;
        check_meta(&f.metadata()?, false)?;
        let mut data = Vec::new();
        f.take(MAX_STATE + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX_STATE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Daemon state exceeds 4 MiB",
            ));
        }
        serde_json::from_slice(&data)
            .map(Some)
            .map_err(io::Error::other)
    }
    pub fn write(&self, kind: Kind, v: &Value) -> Result<(), String> {
        self.write_inner(kind, v).map_err(|e| e.to_string())
    }
    fn write_inner(&self, kind: Kind, v: &Value) -> io::Result<()> {
        // Serialize before touching the destination or creating the state directory.
        let mut bytes = serde_json::to_vec(v).map_err(io::Error::other)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_STATE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Daemon state exceeds 4 MiB",
            ));
        }
        if let Err(e) = check(&self.directory, true) {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
            let parent = self
                .directory
                .parent()
                .ok_or_else(|| io::Error::other("Missing daemon state parent"))?;
            check(parent, true)?;
            if let Err(e) = create_directory(&self.directory) {
                if e.kind() != io::ErrorKind::AlreadyExists {
                    return Err(e);
                }
            }
            check(&self.directory, true)?;
        }
        let destination = self.directory.join(kind.name());
        if let Err(e) = check(&destination, false) {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
        }
        for _ in 0..16 {
            let ticket = TICKET.fetch_add(1, Ordering::Relaxed);
            let name = format!(".{}.{}.{}.tmp", kind.name(), std::process::id(), ticket);
            let path = self.directory.join(name);
            let f = match create_file(&path) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            let mut cleanup = Cleanup(Some(path));
            // Close the exclusive Windows handle before the cleanup guard on either path.
            (|| -> io::Result<()> {
                let mut f = f;
                f.write_all(&bytes)?;
                f.sync_all()
            })()?;
            replace(cleanup.0.as_deref().unwrap(), &destination)?;
            cleanup.0 = None;
            #[cfg(unix)]
            fs::File::open(&self.directory)?.sync_all()?;
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Could not reserve private daemon state temporary file",
        ))
    }
}
struct Cleanup(Option<PathBuf>);
impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}
fn check(path: &Path, dir: bool) -> io::Result<()> {
    check_meta(&fs::symlink_metadata(path)?, dir)
}
fn check_meta(meta: &fs::Metadata, dir: bool) -> io::Result<()> {
    let redirect = meta.file_type().is_symlink();
    #[cfg(windows)]
    let redirect = {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        redirect || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    if redirect || (dir && !meta.is_dir()) || (!dir && !meta.is_file()) {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Daemon state is not a regular non-redirected path",
        ))
    } else {
        Ok(())
    }
}

#[cfg(windows)]
use win::{create_directory, create_file, replace};
#[cfg(unix)]
fn create_directory(p: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(p)
}
#[cfg(unix)]
fn create_file(p: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(p)
}
#[cfg(unix)]
fn replace(a: &Path, b: &Path) -> io::Result<()> {
    fs::rename(a, b)
}
#[cfg(not(any(windows, unix)))]
fn create_directory(_: &Path) -> io::Result<()> {
    Err(io::Error::other("Unsupported state filesystem"))
}
#[cfg(not(any(windows, unix)))]
fn create_file(_: &Path) -> io::Result<fs::File> {
    Err(io::Error::other("Unsupported state filesystem"))
}
#[cfg(not(any(windows, unix)))]
fn replace(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::other("Unsupported state filesystem"))
}

fn required<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    v.as_object()
        .ok_or("Expected a daemon state object")?
        .get(key)
        .ok_or_else(|| format!("Missing state key '{key}'"))
}
fn string(v: &Value, key: &str) -> Result<String, String> {
    let s = required(v, key)?
        .as_str()
        .filter(|x| !x.contains('\0'))
        .ok_or_else(|| format!("Expected string for '{key}'"))?;
    Ok(s.into())
}
fn flag(v: &Value, key: &str) -> Result<bool, String> {
    required(v, key)?
        .as_bool()
        .ok_or_else(|| format!("Expected boolean for '{key}'"))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlaylistRecord {
    pub directory: String,
    pub selected: String,
}
impl PlaylistRecord {
    pub fn decode(v: &Value) -> Result<Self, String> {
        Ok(Self {
            directory: string(v, "directory")?,
            selected: string(v, "selected")?,
        })
    }
    pub fn encode(&self) -> Value {
        json!({"directory":self.directory,"selected":self.selected})
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct History {
    pub order: Vec<usize>,
    pub position: usize,
    pub files: Vec<String>,
}
impl History {
    fn decode(v: &Value) -> Option<Self> {
        let order = v
            .get("history")?
            .as_array()?
            .iter()
            .map(|x| usize::try_from(x.as_u64()?).ok())
            .collect::<Option<Vec<_>>>()?;
        let position = match v.get("position") {
            Some(x) => usize::try_from(x.as_u64()?).ok()?,
            None => 0,
        };
        let files = v
            .get("files")?
            .as_array()?
            .iter()
            .map(|x| x.as_str().filter(|s| !s.contains('\0')).map(str::to_owned))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            order,
            position,
            files,
        })
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionRecord {
    pub source: String,
    pub settings: Settings,
    pub manual: bool,
    pub playlist: bool,
    pub minutes: i32,
    pub history: History,
}
impl SessionRecord {
    pub fn decode(v: &Value) -> Result<Self, String> {
        let settings = parse_config(required(v, "settings")?)?;
        let source = string(v, "source")?;
        let playlist = flag(v, "playlist")?;
        let minutes = if playlist {
            integer(&required(v, "minutes")?.to_string(), 0, 525600)?
        } else {
            0
        };
        let manual = flag(v, "manual")?;
        // Optional stale or malformed history never blocks a still-valid source.
        // Matching filenames, bounds and current index are checked against the live deck.
        let history = History::decode(v).unwrap_or_default();
        Ok(Self {
            source,
            settings,
            manual,
            playlist,
            minutes,
            history,
        })
    }
    pub fn encode(&self) -> Value {
        json!({"source":self.source,"settings":serialize_settings(&self.settings),"manual":self.manual,
            "playlist":self.playlist,"minutes":self.minutes,"history":self.history.order,
            "position":self.history.position,"files":self.history.files})
    }
}
