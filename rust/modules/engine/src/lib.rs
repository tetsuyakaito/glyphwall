// SPDX-License-Identifier: GPL-3.0-or-later
//! Renderer-neutral Linux engine state recovered from Glyphfall's daemon.
use glyphfall_linux_daemon_control::ReplyPeer;
use glyphfall_playlist::{Playlist, ShuffleSource};
use glyphwall_settings::{integer, parse_settings, Effect, Options, Settings};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Monotonic time in nanoseconds, with zero used as the original timer sentinel.
/// Supply timestamps from one common monotonic clock and within its i64 range.
pub type Timestamp = i64;
mod playlist_state;

const SECOND: Timestamp = 1_000_000_000;
const MINUTE: Timestamp = 60 * SECOND;

#[derive(Clone)]
pub struct FolderSelection {
    pub deck: Playlist,
    pub minutes: i32,
    pub settings: Option<Settings>,
    pub output: String,
}
pub trait Backend {
    /// Clones represent the same decoder, including shared playback/error state.
    type Stream: Clone;
    type Frame: Clone;
    type Scene;
    type Prepared;
    fn open_stream(&mut self, file: &Path) -> Result<Self::Stream, String>;
    fn stream_error(&mut self, stream: &Self::Stream) -> Option<String>;
    fn frame(&mut self, stream: &Self::Stream, seconds: f64)
        -> Result<Option<Self::Frame>, String>;
    fn new_scene(&mut self, output: &str, size: [i32; 2]) -> Result<Self::Scene, String>;
    fn scene_size(&self, scene: &Self::Scene) -> [i32; 2];
    fn prepare(
        &mut self,
        scene: &mut Self::Scene,
        frame: Option<&Self::Frame>,
        draw: Settings,
    ) -> Result<Self::Prepared, String>;
    fn handoff(&mut self, scene: &mut Self::Scene, prepared: Self::Prepared, draw: Settings);
}
#[derive(Clone)]
pub struct Playback<S> {
    pub path: PathBuf,
    pub settings: Settings,
    pub stream: S,
    pub origin: Timestamp,
    pub id: u64,
}
type Shared<S> = Rc<RefCell<Playback<S>>>;

pub struct Screen<B: Backend> {
    pub scene: Option<B::Scene>,
    pub source: Option<Shared<B::Stream>>,
    pub due: Timestamp,
    pub shown: Timestamp,
    pub transition_origin: Timestamp,
    pub size: [i32; 2],
    pub dirty: bool,
    pub picture: Option<B::Frame>,
}
impl<B: Backend> Default for Screen<B> {
    fn default() -> Self {
        Self {
            scene: None,
            source: None,
            due: 0,
            shown: 0,
            transition_origin: 0,
            size: [0, 0],
            dirty: false,
            picture: None,
        }
    }
}
pub struct Request<S, P> {
    pub next: Shared<S>,
    pub output: String,
    pub reply: Option<P>,
    pub folder: Option<FolderSelection>,
}
pub struct EngineState<B: Backend, P: ReplyPeer> {
    pub backend: B,
    pub defaults: Settings,
    pub screens: BTreeMap<String, Screen<B>>,
    pub common: Option<Shared<B::Stream>>,
    pub pending: Option<Request<B::Stream, P>>,
    pub last_error: String,
    pub request: u64,
    pub paused: bool,
    pub manual: bool,
    pub frozen: Timestamp,
    pub rotate_at: Timestamp,
    pub playlist_minutes: i32,
    pub playlist_settings: Option<Settings>,
    pub playlist_output: String,
    pub playlist: Playlist,
    pub retry: Option<FolderSelection>,
    pub failed_steps: usize,
    playlist_file: Option<PathBuf>,
    shuffle: Option<ShuffleSource>,
}
fn reply(peer: &impl ReplyPeer, data: serde_json::Value) {
    peer.reply(&serde_json::to_vec(&data).expect("serialize engine reply"));
}
fn seconds(from: Timestamp, to: Timestamp) -> f64 {
    (to - from) as f64 / 1_000_000_000.
}

impl<B: Backend, P: ReplyPeer> EngineState<B, P> {
    pub fn new(backend: B, defaults: Settings) -> Self {
        Self {
            backend,
            defaults,
            screens: BTreeMap::new(),
            common: None,
            pending: None,
            last_error: String::new(),
            request: 0,
            paused: false,
            manual: false,
            frozen: 0,
            rotate_at: 0,
            playlist_minutes: 0,
            playlist_settings: None,
            playlist_output: String::new(),
            playlist: Playlist::default(),
            retry: None,
            failed_steps: 0,
            playlist_file: None,
            shuffle: None,
        }
    }
    pub fn now(&self, wall: Timestamp) -> Timestamp {
        if self.paused {
            self.frozen
        } else {
            wall
        }
    }
    pub fn pause(&mut self, on: bool, wall: Timestamp) {
        if on == self.paused {
            return;
        }
        if on {
            self.frozen = wall;
            if self.pending.as_ref().is_some_and(|p| p.reply.is_none()) {
                self.cancel("Paused");
            }
        } else {
            let delta = wall - self.frozen;
            if self.rotate_at != 0 {
                self.rotate_at += delta;
            }
            let (mut seen, mut shifted) = (BTreeSet::new(), Vec::new());
            if let Some(source) = &self.common {
                seen.insert(Rc::as_ptr(source));
                shifted.push(source);
            }
            for screen in self.screens.values_mut() {
                if let Some(source) = &screen.source {
                    if seen.insert(Rc::as_ptr(source)) {
                        shifted.push(source);
                    }
                    screen.due += delta;
                    screen.shown += delta;
                    screen.transition_origin += delta;
                }
            }
            for source in shifted {
                source.borrow_mut().origin += delta;
            }
        }
        self.paused = on;
    }
    pub fn manual_pause_command(&mut self, command: &str, wall: Timestamp) -> Result<(), String> {
        self.manual = match command {
            "toggle" => !self.manual,
            "pause" => true,
            "resume" => false,
            _ => return Err("Expected pause, resume, or toggle".into()),
        };
        self.pause(self.manual, wall);
        Ok(())
    }
    pub fn cancel(&mut self, reason: &str) {
        if let Some(request) = self.pending.take() {
            if let Some(peer) = request.reply {
                reply(&peer, json!({"error":reason,"id":request.next.borrow().id}));
            }
        }
    }
    /// Override the testable shuffle seed. In normal playback without an override
    /// a host-generated seed is acquired lazily. Deck copies share this source.
    pub fn set_shuffle_seed(&mut self, seed: u32) {
        self.shuffle = Some(ShuffleSource::seeded(seed));
    }
    fn shuffle(&mut self) -> Result<&mut ShuffleSource, String> {
        if self.shuffle.is_none() {
            let mut seed = [0u8; 4];
            fs::File::open("/dev/urandom")
                .and_then(|mut file| file.read_exact(&mut seed))
                .map_err(|e| format!("Cannot initialize playlist shuffle: {e}"))?;
            self.set_shuffle_seed(u32::from_ne_bytes(seed));
        }
        Ok(self.shuffle.as_mut().expect("initialized shuffle"))
    }
    pub fn configure_playlist_file(&mut self, file: PathBuf) {
        let result = playlist_state::restore(&file, &mut self.playlist);
        self.playlist_file = Some(file);
        if let Err(error) = result {
            self.last_error = error;
        }
    }
    pub fn configure_xdg_playlist(&mut self) -> Result<(), String> {
        self.configure_playlist_file(glyphfall_linux_transport::xdg_path(true)?);
        Ok(())
    }
    fn arm_rotation(&mut self, wall: Timestamp) {
        self.failed_steps = 0;
        self.retry = None;
        self.rotate_at = if self.playlist_minutes != 0 {
            self.now(wall) + i64::from(self.playlist_minutes) * MINUTE
        } else {
            0
        };
    }
    fn skip_broken(&mut self, wall: Timestamp) {
        self.failed_steps = self.failed_steps.wrapping_add(1);
        if self.failed_steps >= self.playlist.files().len().wrapping_sub(1) {
            self.arm_rotation(wall);
        } else {
            self.rotate_at = self.now(wall) + SECOND;
        }
    }
    fn save_folder(&mut self, next: Option<FolderSelection>, wall: Timestamp) {
        if let Some(next) = next {
            self.playlist = next.deck;
            self.playlist_minutes = next.minutes;
            self.playlist_settings = next.settings;
            self.playlist_output = next.output;
            self.arm_rotation(wall);
            if let Some(file) = &self.playlist_file {
                if let Err(e) = playlist_state::save(file, &self.playlist) {
                    self.last_error = format!("Playlist state: {e}");
                }
            }
        } else {
            self.playlist_minutes = 0;
            self.playlist_settings = None;
            self.playlist_output.clear();
            self.arm_rotation(wall);
        }
    }
    pub fn rotation_command(&mut self, o: &Options, wall: Timestamp) -> Result<(), String> {
        let minutes = integer(o.get("interval-minutes", ""), 0, 525600)?;
        if self.pending.as_ref().is_some_and(|p| p.reply.is_none()) {
            self.cancel("Rotation changed");
        }
        if self.pending.is_some() {
            return Err("Wait for the current wallpaper switch to finish.".into());
        }
        if minutes != 0 && (self.playlist.files().len() < 2 || self.playlist_settings.is_none()) {
            return Err("Apply a wallpaper from a folder with at least two files first.".into());
        }
        self.playlist_minutes = minutes;
        self.arm_rotation(wall);
        self.last_error.clear();
        Ok(())
    }

    /// Poll preparation and fire an eligible due playlist rotation. Returns the
    /// reference's non-renderer delay bound for the remainder of daemon tick.
    pub fn rotation_and_prepare(&mut self, wall: Timestamp) -> i32 {
        self.rotation_and_prepare_with_clock(|| wall)
    }
    pub fn rotation_and_prepare_with_clock(&mut self, mut clock: impl FnMut() -> Timestamp) -> i32 {
        let wall = clock();
        let outcome = (|| {
            if self.pending.is_none()
                && !self.paused
                && self.playlist_minutes != 0
                && self.now(wall) >= self.rotate_at
            {
                let next = Options::parse_for(&["next".into()], false)?;
                self.select(None, &next, wall)?;
            }
            self.prepare_with_clock(&mut clock)
        })();
        if let Err(error) = outcome {
            self.last_error = error.clone();
            if self.pending.as_ref().is_none_or(|p| p.reply.is_none()) {
                self.skip_broken(clock());
            }
            self.cancel(&error);
        }
        let delay = if self.pending.is_some() { 4 } else { 1000 };
        if !self.paused && self.playlist_minutes != 0 && self.pending.is_none() {
            delay.min(
                (seconds(self.now(clock()), self.rotate_at) * 1000.)
                    .ceil()
                    .clamp(0., 1000.) as i32,
            )
        } else {
            delay
        }
    }

    /// Compatibility entry for the original standalone set adapter.
    pub fn set_file(&mut self, peer: Option<P>, o: &Options) -> Result<(), String> {
        if o.command != "set" || o.has("interval-minutes") {
            return Err("Only single-file set is supported by this engine entry".into());
        }
        self.select(peer, o, 0)
    }

    /// Apply, start a folder, or choose another item with the reference deck.
    pub fn select(&mut self, peer: Option<P>, o: &Options, wall: Timestamp) -> Result<(), String> {
        let step = matches!(o.command.as_str(), "next" | "prev");
        if !(step || matches!(o.command.as_str(), "set" | "playlist")) {
            return Err("Expected set, playlist, next, or prev".into());
        }
        self.request = self.request.wrapping_add(1);
        let output = o
            .get("output", if step { &self.playlist_output } else { "" })
            .to_owned();
        if !output.is_empty() && !self.screens.contains_key(&output) {
            return Err(format!("Unknown output '{output}'. See glyphfall status"));
        }
        if self.screens.is_empty() {
            return Err("No configured outputs".into());
        }
        let mut chosen = None;
        let file = if o.command == "set" {
            let file = PathBuf::from(o.paths.first().ok_or("Expected a local file")?);
            if o.has("interval-minutes") {
                let mut deck = Playlist::default();
                deck.open_at(&file)?;
                chosen = Some(FolderSelection {
                    deck,
                    minutes: 0,
                    settings: None,
                    output: String::new(),
                });
            }
            file
        } else {
            let retry = if peer.is_none() {
                self.retry.take()
            } else {
                None
            };
            let previous = self
                .pending
                .as_ref()
                .filter(|r| r.reply.is_some())
                .and_then(|r| r.folder.clone());
            let mut next = retry.or(previous).unwrap_or_else(|| FolderSelection {
                deck: self.playlist.clone(),
                minutes: self.playlist_minutes,
                settings: self.playlist_settings,
                output: self.playlist_output.clone(),
            });
            if o.command == "playlist" {
                next = FolderSelection {
                    deck: Playlist::default(),
                    minutes: 0,
                    settings: None,
                    output: String::new(),
                };
                next.deck.open(Path::new(
                    o.paths.first().ok_or("Expected wallpaper directory")?,
                ))?;
            } else {
                if next.deck.files().is_empty() {
                    return Err("Apply a file from a folder or start a playlist first.".into());
                }
                if next.deck.files().len() < 2 {
                    return Err("The folder contains only one supported wallpaper.".into());
                }
                next.deck.advance(o.command == "next", self.shuffle()?)?;
            }
            let selected = next
                .deck
                .selected()
                .expect("selected playlist file")
                .to_path_buf();
            chosen = Some(next);
            selected
        };
        if peer.is_none() {
            if let Some(chosen) = &chosen {
                self.retry = Some(chosen.clone());
            }
        }
        if !file.is_absolute() || !file.is_file() {
            return Err(format!("No regular local file: {}", file.display()));
        }
        let file = fs::canonicalize(file).map_err(|e| e.to_string())?;
        let base = if step {
            chosen
                .as_ref()
                .and_then(|p| p.settings)
                .unwrap_or(self.defaults)
        } else {
            self.defaults
        };
        let settings = parse_settings(&o.values, base)?;
        if let Some(selection) = chosen.as_mut() {
            if o.has("interval-minutes") {
                selection.minutes = integer(o.get("interval-minutes", ""), 0, 525600)?;
            } else if !step && o.command == "playlist" {
                selection.minutes = 2;
            }
            if selection.deck.files().len() < 2 {
                selection.minutes = 0;
            }
            if !step
                && (o.command != "set" || !selection.deck.carry_history_on_reapply(&self.playlist))
            {
                selection.deck.deal(true, self.shuffle()?)?;
            }
            selection.output = output.clone();
            selection.settings = Some(settings);
        }
        let same = !o.has("replay")
            && self
                .screens
                .iter()
                .filter(|(name, _)| output.is_empty() || name.as_str() == output)
                .all(|(_, screen)| {
                    screen.source.as_ref().is_some_and(|source| {
                        let source = source.borrow();
                        source.path == file && source.settings == settings
                    })
                });
        self.cancel("Superseded by a newer selection");
        self.last_error.clear();
        if same {
            if output.is_empty() {
                self.common = self.screens.values().next().and_then(|s| s.source.clone());
            }
            self.save_folder(chosen, wall);
            if let Some(peer) = &peer {
                reply(peer, json!({"ok":true,"id":self.request}));
            }
            return Ok(());
        }
        let stream = self.backend.open_stream(&file)?;
        self.pending = Some(Request {
            next: Rc::new(RefCell::new(Playback {
                path: file,
                settings,
                stream,
                origin: 0,
                id: self.request,
            })),
            output,
            reply: peer,
            folder: chosen,
        });
        Ok(())
    }
    pub fn adjust(&mut self, o: &Options, wall: Timestamp) -> Result<(), String> {
        self.adjust_with_clock(o, || wall)
    }
    pub fn adjust_with_clock(
        &mut self,
        o: &Options,
        mut clock: impl FnMut() -> Timestamp,
    ) -> Result<(), String> {
        let output = o.get("output", "");
        if self.pending.is_some() {
            return Err("Wallpaper switch pending. Wait for it to finish and edit again.".into());
        }
        if !output.is_empty() && !self.screens.contains_key(output) {
            return Err(format!("Output no longer available: {output}"));
        }
        let mut changes = Vec::new();
        let mut active = false;
        for (name, screen) in &mut self.screens {
            let Some(old) = screen.source.as_ref() else {
                continue;
            };
            if !output.is_empty() && name != output {
                continue;
            }
            active = true;
            let mut playback = old.borrow().clone();
            let before = playback.settings;
            let after = parse_settings(&o.values, before)?;
            if before == after {
                continue;
            }
            playback.settings = after;
            let mut draw = after;
            if self.paused
                || (before.effect == after.effect
                    && before.rtl == after.rtl
                    && before.duration_ms == after.duration_ms
                    && before.start_cols == after.start_cols
                    && before.seed == after.seed)
            {
                draw.effect = Effect::None;
            }
            let renderer = screen
                .scene
                .as_mut()
                .map(|scene| self.backend.prepare(scene, screen.picture.as_ref(), draw))
                .transpose()?;
            changes.push((name.clone(), playback, renderer, draw));
        }
        if !active {
            return Err("No active wallpaper on the selected output.".into());
        }
        // A live edit restarts the transition, not the media timeline.
        let stamp = self.now(clock());
        for (name, playback, renderer, draw) in changes {
            let s = self.screens.get_mut(&name).expect("selected output");
            if let Some(resource) = renderer {
                self.backend
                    .handoff(s.scene.as_mut().expect("prepared scene"), resource, draw);
            }
            s.source = Some(Rc::new(RefCell::new(playback)));
            s.due = stamp;
            s.transition_origin = stamp;
            s.dirty = true;
        }
        if output.is_empty() {
            if let Some(common) = &self.common {
                let mut source = common.borrow_mut();
                source.settings = parse_settings(&o.values, source.settings)?;
            }
        }
        if output.is_empty() || output == self.playlist_output {
            if let Some(settings) = self.playlist_settings {
                self.playlist_settings = Some(parse_settings(&o.values, settings)?);
            }
        }
        self.last_error.clear();
        Ok(())
    }
    /// Prepare all selected outputs, then commit as a group once a frame exists.
    /// Errors propagate to the driver; it owns last-error/cancellation policy.
    pub fn prepare(&mut self, wall: Timestamp) -> Result<(), String> {
        self.prepare_with_clock(|| wall)
    }
    pub fn prepare_with_clock(
        &mut self,
        mut clock: impl FnMut() -> Timestamp,
    ) -> Result<(), String> {
        let Some(request) = &self.pending else {
            return Ok(());
        };
        let next = request.next.clone();
        let output = request.output.as_str();
        let playback = next.borrow();
        if let Some(error) = self.backend.stream_error(&playback.stream) {
            return Err(error);
        }
        let Some(frame) = self.backend.frame(&playback.stream, 0.)? else {
            return Ok(());
        };
        let mut draw = playback.settings;
        drop(playback);
        if self.paused {
            draw.effect = Effect::None;
        }
        let mut prepared = Vec::new();
        for (name, s) in &mut self.screens {
            if !output.is_empty() && name != output {
                continue;
            }
            let renderer = if let Some(scene) = s.scene.as_mut() {
                self.backend.prepare(scene, Some(&frame), draw)?
            } else {
                let mut scene = self.backend.new_scene(name, s.size)?;
                let prepared = self.backend.prepare(&mut scene, Some(&frame), draw)?;
                s.scene = Some(scene);
                prepared
            };
            prepared.push((name.clone(), renderer));
        }
        if prepared.is_empty() {
            return Err("Selected output disappeared".into());
        }
        // Decoding and preparing every target can take multiple frame periods.
        // They do not consume the new wallpaper's playback or transition time.
        let stamp = self.now(clock());
        next.borrow_mut().origin = stamp;
        for (name, renderer) in prepared {
            let s = self.screens.get_mut(&name).expect("prepared output");
            self.backend
                .handoff(s.scene.as_mut().expect("prepared scene"), renderer, draw);
            s.source = Some(next.clone());
            s.dirty = true;
            s.due = stamp;
            s.transition_origin = stamp;
            s.picture = Some(frame.clone());
        }
        if output.is_empty() {
            self.common = Some(next.clone());
        }
        self.last_error.clear();
        let request = self.pending.take().expect("prepared request");
        self.save_folder(request.folder, clock());
        if let Some(peer) = request.reply {
            reply(&peer, json!({"ok":true,"id":next.borrow().id}));
        }
        Ok(())
    }

    pub fn update_outputs(
        &mut self,
        outputs: &[(String, [i32; 2])],
        wall: Timestamp,
    ) -> Result<(), String> {
        self.update_outputs_with_clock(outputs, || wall)
    }

    pub fn update_outputs_with_clock(
        &mut self,
        outputs: &[(String, [i32; 2])],
        mut clock: impl FnMut() -> Timestamp,
    ) -> Result<(), String> {
        let frozen = self.paused.then_some(self.frozen);
        let mut now = || frozen.unwrap_or_else(&mut clock);
        self.screens
            .retain(|name, _| outputs.iter().any(|(new, _)| new == name));
        for (name, size) in outputs {
            let s = self.screens.entry(name.clone()).or_default();
            s.size = *size;
            if s.source.is_some() && s.scene.is_none() {
                continue;
            }
            if s.scene
                .as_ref()
                .is_some_and(|scene| self.backend.scene_size(scene) == *size)
            {
                continue;
            }
            if s.scene.is_none() && s.source.is_none() {
                s.source = self.common.clone();
            }
            s.scene = Some(self.backend.new_scene(name, *size)?);
            if let Some(source) = s.source.as_ref() {
                let source = source.borrow();
                // Scene allocation may have taken time. Use the current
                // media position, without restarting the shared playback.
                let frame = self
                    .backend
                    .frame(&source.stream, seconds(source.origin, now()))?;
                let mut direct = source.settings;
                direct.effect = Effect::None;
                let scene = s.scene.as_mut().expect("updated scene");
                let prepared = self.backend.prepare(scene, frame.as_ref(), direct)?;
                self.backend.handoff(scene, prepared, direct);
                let stamp = now();
                s.dirty = true;
                s.due = stamp;
                s.transition_origin = stamp;
                s.picture = frame;
            }
        }
        Ok(())
    }
}
