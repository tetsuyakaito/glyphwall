// SPDX-License-Identifier: GPL-3.0-or-later
//! Playlist order/history and media enumeration for Glyphfall.
//! The caller owns a process-wide shuffle source: decks can be copied without
//! rolling back random state, including when a daemon request is superseded.
use std::{fs, path::{Path, PathBuf}};

/// MT19937 for generating wallpaper order. Not for security-sensitive use.
pub struct ShuffleSource { x: [u32; 624], cursor: usize }

impl ShuffleSource {
    /// For normal playback supply a 32-bit seed obtained from the host's RNG.
    pub fn seeded(seed: u32) -> Self {
        let mut x = [0; 624];
        x[0] = seed;
        for i in 1..624 {
            let z = x[i-1] ^ (x[i-1] >> 30);
            x[i] = 1812433253u32.wrapping_mul(z).wrapping_add(i as u32);
        }
        Self { x, cursor: 624 }
    }
    fn draw(&mut self) -> u32 {
        if self.cursor == 624 {
            for i in 0..624 {
                let y = (self.x[i] & 0x80000000) | (self.x[(i+1)%624] & 0x7fffffff);
                self.x[i] = self.x[(i+397)%624] ^ (y >> 1) ^ if y & 1 != 0 { 0x9908b0df } else { 0 };
            }
            self.cursor = 0;
        }
        let mut t = self.x[self.cursor];
        self.cursor += 1;
        t ^= t >> 11;
        t ^= (t << 7) & 0x9d2c5680;
        t ^= (t << 15) & 0xefc60000;
        t ^ (t >> 18)
    }
    fn below(&mut self, limit: u64) -> usize {
        debug_assert!(limit > 0);
        if limit == (1u64<<32) { return self.draw() as usize; }
        if limit > (1u64<<32) {
            let max = limit-1;
            loop {
                let upper = self.below((max>>32)+1) as u64;
                let value = (upper << 32) | self.draw() as u64;
                if value <= max { return value as usize; }
            }
        }
        let b = limit as u32;
        let threshold = b.wrapping_neg() % b;
        loop {
            let m = u64::from(self.draw()) * u64::from(b);
            if m as u32 >= threshold { return (m >> 32) as usize; }
        }
    }
    fn shuffle(&mut self, values: &mut [usize]) {
        let n = values.len() as u64;
        if n < 2 { return; }
        if u64::from(u32::MAX) / n >= n {
            let mut i = 1;
            if n % 2 == 0 { values.swap(i, self.below(2)); i += 1; }
            while i < values.len() {
                let b = i + 2;
                let d = self.below((i as u64 + 1) * b as u64);
                values.swap(i, d / b);
                values.swap(i+1, d % b);
                i += 2;
            }
        } else {
            for i in 1..values.len() { values.swap(i, self.below(i as u64 + 1)); }
        }
    }
}

// C++ filesystem::directory_entry::is_regular_file follows symbolic links,
// treats ENOENT/ENOTDIR as not-found, and reports other status failures.
// Path::is_file suppresses every error, accidentally accepting a folder
// with an unreadable/looping supported wallpaper instead of rejecting it.
#[cfg(unix)]
fn regular_media_file(path: &Path) -> Result<bool, String> {
    use std::io::ErrorKind;
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(false),
        Err(e) => {
            let message = e.to_string();
            let message = message.rsplit_once(" (os error ")
                .map_or(message.as_str(), |(msg, _)| msg);
            Err(format!("filesystem error: status: {} [{}]", message, path.display()))
        }
    }
}
#[cfg(not(unix))]
fn regular_media_file(path: &Path) -> Result<bool, String> { Ok(path.is_file()) }

#[derive(Clone, Default, Debug)]
pub struct Playlist {
    directory: PathBuf,
    files: Vec<PathBuf>,
    index: usize,
    order: Vec<usize>,
    position: usize,
}
impl Playlist {
    pub fn directory(&self) -> &Path { &self.directory }
    pub fn files(&self) -> &[PathBuf] { &self.files }
    pub fn index(&self) -> usize { self.index }
    pub fn order(&self) -> &[usize] { &self.order }
    pub fn position(&self) -> usize { self.position }
    pub fn selected(&self) -> Option<&Path> { self.files.get(self.index).map(PathBuf::as_path) }

    /// Inspect a folder non-recursively, following symlinks to regular files.
    pub fn open(&mut self, dir: &Path) -> Result<(), String> {
        if !dir.is_dir() { return Err(format!("Expected wallpaper directory: {}", dir.display())); }
        self.directory = fs::canonicalize(dir).map_err(|e| e.to_string())?;
        self.files.clear();
        for entry in fs::read_dir(&self.directory).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            let supported = path.extension().and_then(|e| e.to_str()).map(|e|
                ["png", "jpg", "jpeg", "webp", "mp4", "mkv", "webm"].iter().any(|x| e.eq_ignore_ascii_case(x))
            ).unwrap_or(false);
            if supported && regular_media_file(&path)? { self.files.push(path); }
        }
        if self.files.is_empty() { return Err(format!("No supported files in {}", self.directory.display())); }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            self.files.sort_unstable_by(|a,b| a.as_os_str().encode_wide().cmp(b.as_os_str().encode_wide()));
        }
        #[cfg(not(windows))]
        self.files.sort_unstable();
        self.index = 0;
        Ok(())
    }
    pub fn open_at(&mut self, file: &Path) -> Result<(), String> {
        if !file.is_absolute() { return Err("Select a local file using its absolute path".into()); }
        let missing = "The selected file is missing from its folder";
        #[cfg(unix)]
        let name = {
            // Native filesystem::path retains trailing slash, "." and ".."
            // as lexical filename components; std::path::Path normalizes them.
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            let raw = file.as_os_str().as_bytes();
            let split = raw.iter().rposition(|b| *b == b'/').unwrap();
            let prefix = &raw[..split];
            let end = prefix.iter().rposition(|b| *b != b'/').map_or(0, |i| i+1);
            let parent = if end == 0 { Path::new("/") } else { Path::new(OsStr::from_bytes(&prefix[..end])) };
            self.open(parent)?;
            let base = &raw[split+1..];
            if base.is_empty() || base == b"." || base == b".." { return Err(missing.into()); }
            OsStr::from_bytes(base)
        };
        #[cfg(not(unix))]
        let name = {
            self.open(file.parent().unwrap_or(file))?;
            file.file_name().ok_or(missing)?
        };
        let target = self.directory.join(name);
        self.index = self.files.iter().position(|x| x == &target).ok_or(missing)?;
        Ok(())
    }
    pub fn deal(&mut self, initial: bool, r: &mut ShuffleSource) -> Result<(), String> {
        let n = self.files.len();
        if n == 0 || self.index >= n { return Err("No supported wallpaper to shuffle.".into()); }
        if initial {
            self.order.clear();
            self.position = 0;
        } else if self.order.len() >= 2*n {
            self.order.drain(..n);
            self.position = self.position.checked_sub(n).ok_or("Invalid playlist position")?;
        }
        let start = self.order.len();
        self.order.extend(0..n);
        let deck = &mut self.order[start..];
        r.shuffle(deck);
        if initial {
            deck.swap(0, deck.iter().position(|&x| x == self.index).unwrap());
        } else if n > 1 && deck[0] == self.index {
            deck.swap(0, 1 + r.below((n-1) as u64));
        }
        Ok(())
    }
    pub fn advance(&mut self, forward: bool, r: &mut ShuffleSource) -> Result<(), String> {
        if self.files.len() < 2 { return Err("The folder contains only one supported wallpaper.".into()); }
        if self.order.is_empty() { self.deal(true, r)?; }
        if forward {
            if self.position+1 == self.order.len() { self.deal(false,r)?; }
            self.position += 1;
        } else if self.position != 0 {
            self.position -= 1;
        } else { self.order.rotate_right(1); }
        self.index = self.order[self.position];
        Ok(())
    }
    /// Windows session restore validates saved history before installing it.
    pub fn restore_history(&mut self, order: Vec<usize>, pos: usize, names: &[std::ffi::OsString]) -> bool {
        if order.get(pos) != Some(&self.index) || order.len() > self.files.len()*2 ||
            !order.iter().all(|&i| i < self.files.len()) ||
            !self.files.iter().map(|p| p.file_name()).eq(names.iter().map(|n| Some(n.as_os_str()))) {
            return false;
        }
        self.order = order;
        self.position = pos;
        true
    }
    /// Restore the persisted last selection only when still present.
    pub fn restore_selection(&mut self, selected: &Path) {
        if let Some(i) = self.files.iter().position(|p| p == selected) { self.index = i; }
    }
    /// Preserve the committed deck only on a reapply of the same selection.
    pub fn carry_history_on_reapply(&mut self, prior: &Self) -> bool {
        if prior.order.is_empty() || self.files != prior.files || self.index != prior.index { return false; }
        self.order.clone_from(&prior.order); self.position = prior.position; true
    }
}

#[cfg(test)]
mod test {
    use super::*;
    #[test] fn mt_default_sequence() {
        let mut r = ShuffleSource::seeded(5489);
        assert_eq!([r.draw(),r.draw(),r.draw(),r.draw()], [3499211612,581869302,3890346734,3586334585]);
    }
    fn deck(n:usize) -> Playlist {
        Playlist { files: (0..n).map(|i| i.to_string().into()).collect(), ..Default::default() }
    }
    #[test] fn edge_and_restore_validation() {
        let mut p = deck(3);
        let names = ["0","1","2"].map(Into::into);
        assert!(!p.restore_history(vec![1,0,5],1,&names));
        assert!(!p.restore_history(vec![1,2,0],1,&names));
        assert!(!p.restore_history(vec![1,2,0],3,&names));
        assert!(!p.restore_history(vec![1,2,0],2,&names[..2]));
        assert!(!p.restore_history(vec![0;7],1,&names));
        assert!(p.restore_history(vec![1,2,0],2,&names));
        let mut copy = deck(3);
        assert!(copy.carry_history_on_reapply(&p)); assert_eq!(copy.position(),2);
        copy.restore_selection(Path::new("2")); assert!(!copy.carry_history_on_reapply(&p));
        copy.restore_selection(Path::new("absent")); assert_eq!(copy.index(),2);
        assert!(deck(1).advance(true,&mut ShuffleSource::seeded(0)).is_err());
    }
}
