// SPDX-License-Identifier: GPL-3.0-or-later
//! Same-logon pipe-facing command dispatch for the recovered Windows primary engine.
use glyphfall_playlist::{Playlist, ShuffleSource};
pub use glyphfall_policy_recovery::Decision;
pub mod power;
use glyphwall_settings::{integer, parse_settings, serialize_settings, Options, Settings};
use serde_json::{json, Value};
use std::{
    hash::{BuildHasher, RandomState},
    path::{Path, PathBuf},
};
pub mod rotation;
pub mod state;
use rotation::Rotation;
use state::{History, Kind, PlaylistRecord, SessionRecord, Store};
pub const PRIMARY: &str = "Primary display";
pub type Stamp = i64;

pub fn validate(args: Vec<String>) -> Result<(String, Options), String> {
    let o = Options::parse_for(&args, true)?;
    Ok((o.command.clone(), o))
}
/// Portable message validation for fixtures; production feeds the same CLI parser
/// into the authenticated native PipeListener and does not read raw transport bytes here.
pub fn decode(packet: &[u8]) -> Result<Options, String> {
    glyphfall_wire::win_listener_policy::validate(packet, validate)
}

pub trait Peer {
    fn reply(self, reply: Value);
}
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub size: Option<(i32, i32)>,
    pub gpu: String,
    pub phase: &'static str,
    pub width: i32,
    pub fps: f64,
    pub frames: u64,
    pub missed: u64,
    pub present_ms: f64,
    pub pts: f64,
    pub visible: bool,
    pub host_error: String,
}
pub trait Engine {
    fn power_decision(&mut self, _clock: &mut dyn FnMut() -> Stamp, manual: bool) -> Decision {
        power::manual_decision(manual)
    }
    fn tick(
        &mut self,
        clock: &mut dyn FnMut() -> Stamp,
        decision: &Decision,
    ) -> Result<i32, String>;
    fn dispatch(&mut self, delay_ms: i32) -> Result<bool, String>;
    fn set(&mut self, path: &Path, settings: Settings, id: u64) -> Result<(), String>;
    fn set_restoring(&mut self, path: &Path, settings: Settings, id: u64) -> Result<(), String>;
    fn initialize_output(&mut self) {}
    fn adjust(
        &mut self,
        settings: Settings,
        clock: &mut dyn FnMut() -> Stamp,
    ) -> Result<(), String>;
    fn cancel_pending(&mut self);
    fn pending(&self) -> bool;
    fn selection_revision(&self) -> u64;
    fn media_error(&self) -> &str;
    fn snapshot(&self) -> Snapshot;
    fn retry(&mut self);
    fn stop(&mut self);
}
pub trait PathLookup {
    fn regular_canonical(&self, path: &str) -> Result<PathBuf, String>;
    fn list_folder(&self, path: &str) -> Result<Playlist, String> {
        let mut p = Playlist::default();
        p.open(Path::new(path))?;
        Ok(p)
    }
    fn folder_from_file(&self, path: &str) -> Result<Playlist, String> {
        let mut p = Playlist::default();
        p.open_at(Path::new(path))?;
        Ok(p)
    }
    // Canonical Windows drive paths have a verbatim prefix. Persist and compare
    // the same display path for both native and injected filesystem adapters.
    fn source_label(&self, p: &Path) -> String {
        let s = p.to_string_lossy();
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned()
    }
}
#[derive(Clone)]
struct Selection {
    source: PathBuf,
    settings: Settings,
    id: u64,
}
#[derive(Clone, Default)]
struct Folder {
    deck: Playlist,
    minutes: i32,
    settings: Option<Settings>,
    output: String,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum RequestKind {
    Interactive,
    Timer,
    Restore,
}
struct Pending<P> {
    selected: Selection,
    previous_revision: u64,
    kind: RequestKind,
    peer: Option<P>,
    folder: Option<Folder>,
}
pub struct Daemon<E: Engine, P: Peer, L: PathLookup> {
    pub engine: E,
    paths: L,
    defaults: Settings,
    manual: bool,
    decision: Decision,
    frozen: Stamp,
    playlist: Folder,
    state: Option<Store>,
    retry_folder: Option<Folder>,
    rotation: Rotation,
    shuffle: ShuffleSource,
    quit: bool,
    stopped: bool,
    request: u64,
    active: Option<Selection>,
    pending: Option<Pending<P>>,
    last: String,
    observed_media_error: String,
}
impl<E: Engine, P: Peer, L: PathLookup> Daemon<E, P, L> {
    pub fn new(engine: E, paths: L, defaults: Settings) -> Self {
        Self {
            engine,
            paths,
            defaults,
            manual: false,
            decision: power::manual_decision(false),
            frozen: 0,
            playlist: Folder::default(),
            state: None,
            retry_folder: None,
            rotation: Rotation::default(),
            // Shuffle is purely cosmetic; seed once per daemon and keep this
            // source shared across pending and committed deck copies.
            shuffle: ShuffleSource::seeded(RandomState::new().hash_one("Glyphfall playlist") as u32),
            quit: false,
            stopped: false,
            request: 0,
            active: None,
            pending: None,
            last: String::new(),
            observed_media_error: String::new(),
        }
    }
    pub fn quitting(&self) -> bool {
        self.quit
    }
    pub fn set_shuffle_seed(&mut self, seed: u32) {
        self.shuffle = ShuffleSource::seeded(seed);
    }
    /// Read only the provided app-state directory. Invalid persisted data is
    /// surfaced in status and never replaced until a valid selection commits.
    pub fn load_startup(&mut self, store: Store, restore: bool, clock: &mut dyn FnMut() -> Stamp) {
        self.state = Some(store.clone());
        let playlist = (|| {
            let Some(raw) = store.read(Kind::Playlist)? else {
                return Ok(());
            };
            let record = PlaylistRecord::decode(&raw)?;
            let mut deck = self.paths.list_folder(&record.directory)?;
            let found = deck
                .files()
                .iter()
                .find(|p| self.paths.source_label(p) == record.selected)
                .cloned();
            if let Some(found) = found {
                deck.restore_selection(&found);
            }
            self.playlist = Folder {
                deck,
                ..Folder::default()
            };
            Ok::<_, String>(())
        })();
        if let Err(error) = playlist {
            self.last = format!("Playlist state: {error}");
        }
        if restore {
            let session = (|| {
                let Some(raw) = store.read(Kind::Session)? else {
                    return Ok(());
                };
                let record = SessionRecord::decode(&raw)?;
                self.engine.initialize_output();
                self.restore_selection(record, clock)
            })();
            if let Err(error) = session {
                self.last = format!("Restore: {error}");
            }
        }
    }
    fn restore_selection(
        &mut self,
        r: SessionRecord,
        clock: &mut dyn FnMut() -> Stamp,
    ) -> Result<(), String> {
        self.pause(r.manual, clock);
        self.request = self.request.wrapping_add(1);
        if self.engine.snapshot().size.is_none() {
            return Err("No configured outputs".into());
        }
        let path = self.paths.regular_canonical(&r.source)?;
        let folder = if r.playlist {
            let mut deck = self.paths.folder_from_file(&r.source)?;
            if !deck.carry_history_on_reapply(&self.playlist.deck) {
                deck.deal(true, &mut self.shuffle)?;
            }
            let names = r
                .history
                .files
                .into_iter()
                .map(std::ffi::OsString::from)
                .collect::<Vec<_>>();
            deck.restore_history(r.history.order, r.history.position, &names);
            let minutes = if deck.files().len() > 1 { r.minutes } else { 0 };
            Some(Folder {
                deck,
                minutes,
                settings: Some(r.settings),
                output: String::new(),
            })
        } else {
            None
        };
        let previous_revision = self.engine.selection_revision();
        self.engine.set_restoring(&path, r.settings, self.request)?;
        self.cancel_prior_without_engine("Superseded by a newer selection");
        self.last.clear();
        self.pending = Some(Pending {
            selected: Selection {
                source: path,
                settings: r.settings,
                id: self.request,
            },
            previous_revision,
            kind: RequestKind::Restore,
            peer: None,
            folder,
        });
        Ok(())
    }
    fn save_playlist(&mut self) {
        let Some(store) = &self.state else {
            return;
        };
        let Some(selected) = self.playlist.deck.selected() else {
            return;
        };
        let record = PlaylistRecord {
            directory: self.paths.source_label(self.playlist.deck.directory()),
            selected: self.paths.source_label(selected),
        };
        if let Err(error) = store.write(Kind::Playlist, &record.encode()) {
            self.last = format!("Playlist state: {error}");
        }
    }
    fn save_session(&mut self) {
        let (Some(store), Some(active)) = (&self.state, &self.active) else {
            return;
        };
        let record = SessionRecord {
            source: self.paths.source_label(&active.source),
            settings: active.settings,
            manual: self.manual,
            playlist: self.playlist.settings.is_some(),
            minutes: self.playlist.minutes,
            history: History {
                order: self.playlist.deck.order().to_vec(),
                position: self.playlist.deck.position(),
                files: self
                    .playlist
                    .deck
                    .files()
                    .iter()
                    .map(|p| {
                        p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect(),
            },
        };
        if let Err(error) = store.write(Kind::Session, &record.encode()) {
            self.last = format!("Save session: {error}");
        }
    }
    fn now(&self, clock: &mut dyn FnMut() -> Stamp) -> Stamp {
        if self.decision.paused {
            self.frozen
        } else {
            clock()
        }
    }
    fn cancel_selection(&mut self, error: &str) {
        if self.pending.is_some() {
            self.engine.cancel_pending();
        }
        self.cancel_prior_without_engine(error);
    }
    fn cancel_prior_without_engine(&mut self, error: &str) {
        if let Some(old) = self.pending.take() {
            if let Some(peer) = old.peer {
                peer.reply(json!({"error":error,"id":old.selected.id}));
            }
        }
    }
    fn arm_rotation(&mut self, clock: &mut dyn FnMut() -> Stamp) {
        self.retry_folder = None;
        let now = if self.playlist.minutes != 0 {
            self.now(clock)
        } else {
            0
        };
        self.rotation.arm(self.playlist.minutes, now);
    }
    fn skip_broken(&mut self, clock: &mut dyn FnMut() -> Stamp) {
        let now = self.now(clock);
        if self
            .rotation
            .broken(self.playlist.deck.files().len(), self.playlist.minutes, now)
        {
            self.retry_folder = None;
        }
    }
    fn save_folder(&mut self, folder: Option<Folder>, clock: &mut dyn FnMut() -> Stamp) {
        let persist = folder.is_some();
        if let Some(p) = folder {
            self.playlist = p;
        } else {
            self.playlist.minutes = 0;
            self.playlist.settings = None;
            self.playlist.output.clear();
        }
        self.arm_rotation(clock);
        if persist {
            self.save_playlist();
        }
    }
    fn rotation_command(
        &mut self,
        o: Options,
        clock: &mut dyn FnMut() -> Stamp,
    ) -> Result<Value, String> {
        let minutes = integer(o.get("interval-minutes", ""), 0, 525600)?;
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.kind == RequestKind::Timer)
        {
            self.cancel_selection("Rotation changed");
        }
        if self.pending.is_some() {
            return Err("Wait for the current wallpaper switch to finish.".into());
        }
        if minutes != 0
            && (self.playlist.deck.files().len() < 2 || self.playlist.settings.is_none())
        {
            return Err("Apply a wallpaper from a folder with at least two files first.".into());
        }
        self.playlist.minutes = minutes;
        self.arm_rotation(clock);
        self.last.clear();
        Ok(json!({"ok":true}))
    }
    fn pause(&mut self, next: bool, clock: &mut dyn FnMut() -> Stamp) {
        self.manual = next;
        self.sync_power(clock);
    }
    fn sync_power(&mut self, clock: &mut dyn FnMut() -> Stamp) {
        let next = self.engine.power_decision(clock, self.manual);
        if next.paused != self.decision.paused {
            let wall = clock();
            if next.paused {
                self.frozen = wall;
                if self
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.kind == RequestKind::Timer)
                {
                    self.cancel_selection("Paused");
                }
            } else {
                self.rotation.shift(wall - self.frozen);
            }
        }
        self.decision = next;
    }
    fn media_tick(&mut self, clock: &mut dyn FnMut() -> Stamp) -> Result<i32, String> {
        if self.pending.is_none()
            && !self.decision.paused
            && self.playlist.minutes != 0
            && self.now(clock) >= self.rotation.due()
        {
            let o = Options::parse_for(&["next".into()], true)?;
            if let Err(error) = self.select(None, o, clock) {
                self.last = error;
                self.skip_broken(clock);
            }
        }
        let delay = self.engine.tick(clock, &self.decision);
        let e = self.engine.media_error();
        if e != self.observed_media_error {
            self.observed_media_error = e.into();
            if !e.is_empty() {
                self.last = e.into();
            }
        }
        if !self.engine.pending() {
            if let Some(p) = self.pending.take() {
                let message = if self.engine.selection_revision() != p.previous_revision {
                    // Reflect commit even if the subsequent draw failed in this tick.
                    self.last = e.into();
                    let id = p.selected.id;
                    self.active = Some(p.selected);
                    self.save_folder(p.folder, clock);
                    self.save_session();
                    json!({"ok":true,"id":id})
                } else {
                    let error = if e.is_empty() {
                        "Wallpaper preparation did not complete"
                    } else {
                        e
                    };
                    self.last = if p.kind == RequestKind::Restore {
                        format!("Restore: {error}")
                    } else {
                        error.into()
                    };
                    let message = json!({"error":error,"id":p.selected.id});
                    if p.kind == RequestKind::Timer {
                        self.skip_broken(clock);
                    }
                    message
                };
                if let Some(peer) = p.peer {
                    peer.reply(message);
                }
            }
        }
        let delay = delay?;
        if self.pending.is_none() && !self.decision.paused && self.playlist.minutes != 0 {
            Ok(self.rotation.limit_delay(self.now(clock), delay))
        } else {
            Ok(delay)
        }
    }
    pub fn status(&self) -> Value {
        let s = self.engine.snapshot();
        let outputs = if let Some((w, h)) = s.size {
            let mut o = json!({"output":PRIMARY,"size":[w,h],"source":"","phase":"empty","width":0,
                "fps":0,"frames":s.frames,"missed_intervals":s.missed,"present_ms":s.present_ms,
                "pts":0,"id":0});
            if let Some(p) = &self.active {
                o["source"] = json!(self.paths.source_label(&p.source));
                o["phase"] = json!(s.phase);
                o["width"] = json!(s.width);
                o["fps"] = json!(if self.decision.paused { 0. } else { s.fps });
                o["pts"] = json!(s.pts);
                o["id"] = json!(p.id);
                o["settings"] = serialize_settings(&p.settings);
            }
            vec![o]
        } else {
            vec![]
        };
        let pending = self
            .pending
            .as_ref()
            .map(|p| self.paths.source_label(&p.selected.source))
            .unwrap_or_default();
        json!({"outputs":outputs,"explicit_overrides":true,"live_settings":true,"backend":"windows","gpu":s.gpu,
            "paused":self.decision.paused,"manual_paused":self.manual,"reason":self.decision.reason,
            "unloaded":self.decision.unload,"fps_cap":self.decision.fps_cap,"host_error":s.host_error,"visible":s.visible,"pending":pending,
            "request_id":self.request,"last_error":self.last,"playlist":self.paths.source_label(self.playlist.deck.directory()),
            "playlist_count":self.playlist.deck.files().len(),"playlist_active":self.playlist.settings.is_some(),
            "playlist_index":self.playlist.deck.index(),"playlist_output":self.playlist.output,
            "interval_minutes":self.playlist.minutes})
    }
    fn select(
        &mut self,
        mut peer: Option<P>,
        o: Options,
        clock: &mut dyn FnMut() -> Stamp,
    ) -> Result<(), String> {
        let from_timer = peer.is_none();
        self.request = self.request.wrapping_add(1);
        let prepared = (|| {
            let step = matches!(o.command.as_str(), "next" | "prev");
            let output = o
                .get("output", if step { &self.playlist.output } else { "" })
                .to_owned();
            let available = self.engine.snapshot().size.is_some();
            if !output.is_empty() && (output != PRIMARY || !available) {
                return Err(format!("Unknown output '{output}'. See glyphfall status"));
            }
            if !available {
                return Err("No configured outputs".into());
            }
            let (path, mut chosen) = if o.command == "set" {
                let raw = o
                    .paths
                    .first()
                    .ok_or("Unexpected number of paths for set")?;
                let chosen = if o.has("interval-minutes") {
                    Some(Folder {
                        deck: self.paths.folder_from_file(raw)?,
                        ..Folder::default()
                    })
                } else {
                    None
                };
                (PathBuf::from(raw), chosen)
            } else if o.command == "playlist" {
                let raw = o
                    .paths
                    .first()
                    .ok_or("Unexpected number of paths for playlist")?;
                let deck = self.paths.list_folder(raw)?;
                let path = deck
                    .selected()
                    .ok_or("No supported wallpaper to shuffle.")?
                    .to_path_buf();
                (
                    path,
                    Some(Folder {
                        deck,
                        ..Folder::default()
                    }),
                )
            } else if step {
                let retry = if from_timer {
                    self.retry_folder.take()
                } else {
                    None
                };
                let prior = self
                    .pending
                    .as_ref()
                    .filter(|x| x.kind != RequestKind::Timer)
                    .and_then(|x| x.folder.clone());
                let mut next = retry.or(prior).unwrap_or_else(|| self.playlist.clone());
                if next.deck.files().is_empty() {
                    return Err("Apply a file from a folder or start a playlist first.".into());
                }
                next.deck.advance(o.command == "next", &mut self.shuffle)?;
                let path = next
                    .deck
                    .selected()
                    .ok_or("No supported wallpaper to shuffle.")?
                    .to_path_buf();
                (path, Some(next))
            } else {
                return Err("Expected set, playlist, next, or prev".into());
            };
            if from_timer {
                if let Some(folder) = &chosen {
                    self.retry_folder = Some(folder.clone());
                }
            }
            let raw = path.to_str().ok_or("Expected a Unicode local file")?;
            let path = self.paths.regular_canonical(raw)?;
            let defaults = if step {
                chosen
                    .as_ref()
                    .and_then(|p| p.settings)
                    .unwrap_or(self.defaults)
            } else {
                self.defaults
            };
            let settings = parse_settings(&o.values, defaults)?;
            if let Some(folder) = &mut chosen {
                if o.has("interval-minutes") {
                    folder.minutes = integer(o.get("interval-minutes", ""), 0, 525600)?;
                } else if o.command == "playlist" {
                    folder.minutes = 2;
                }
                if folder.deck.files().len() < 2 {
                    folder.minutes = 0;
                }
                if !step
                    && (o.command != "set"
                        || !folder.deck.carry_history_on_reapply(&self.playlist.deck))
                {
                    folder.deck.deal(true, &mut self.shuffle)?;
                }
                folder.settings = Some(settings);
                folder.output = output;
            }
            Ok((path, settings, chosen))
        })();
        let (path, settings, folder) = match prepared {
            Ok(x) => x,
            Err(error) => {
                self.last = error;
                if let Some(peer) = peer.take() {
                    peer.reply(json!({"error":self.last}));
                }
                return Err(self.last.clone());
            }
        };
        let same = !o.has("replay")
            && self
                .active
                .as_ref()
                .is_some_and(|p| p.source == path && p.settings == settings);
        if same {
            self.cancel_selection("Superseded by a newer selection");
            self.last.clear();
            self.save_folder(folder, clock);
            self.save_session();
            if let Some(peer) = peer.take() {
                peer.reply(json!({"ok":true,"id":self.request}));
            }
            return Ok(());
        }
        let previous_revision = self.engine.selection_revision();
        match self.engine.set(&path, settings, self.request) {
            Ok(()) => {
                self.cancel_prior_without_engine("Superseded by a newer selection");
                self.last.clear();
                self.pending = Some(Pending {
                    selected: Selection {
                        source: path,
                        settings,
                        id: self.request,
                    },
                    previous_revision,
                    kind: if from_timer {
                        RequestKind::Timer
                    } else {
                        RequestKind::Interactive
                    },
                    peer,
                    folder,
                });
                Ok(())
            }
            Err(error) => {
                self.last = error;
                if let Some(peer) = peer {
                    peer.reply(json!({"error":self.last}));
                }
                Err(self.last.clone())
            }
        }
    }
    fn adjust(&mut self, o: Options, clock: &mut dyn FnMut() -> Stamp) -> Result<Value, String> {
        let output = o.get("output", "");
        if self.pending.is_some() {
            return Err("Wallpaper switch pending. Wait for it to finish and edit again.".into());
        }
        if !output.is_empty() && (output != PRIMARY || self.engine.snapshot().size.is_none()) {
            return Err(format!("Output no longer available: {output}"));
        }
        let active = self
            .active
            .as_mut()
            .ok_or("No active wallpaper on the selected output.")?;
        let changed = parse_settings(&o.values, active.settings)?;
        let playlist_settings = if output.is_empty() || output == self.playlist.output {
            self.playlist
                .settings
                .map(|old| parse_settings(&o.values, old))
                .transpose()?
        } else {
            self.playlist.settings
        };
        self.engine.adjust(changed, clock)?;
        active.settings = changed;
        self.playlist.settings = playlist_settings;
        self.last.clear();
        self.observed_media_error = self.engine.media_error().into();
        Ok(json!({"ok":true}))
    }
    pub fn command(&mut self, peer: P, options: Options, clock: &mut dyn FnMut() -> Stamp) {
        match options.command.as_str() {
            "status" => peer.reply(self.status()),
            "set" | "playlist" | "next" | "prev" => {
                let _ = self.select(Some(peer), options, clock);
            }
            "rotation" => match self.rotation_command(options, clock) {
                Ok(reply) => {
                    self.save_session();
                    peer.reply(reply);
                }
                Err(error) => {
                    self.last = error;
                    peer.reply(json!({"error":self.last}));
                }
            },
            "adjust" => match self.adjust(options, clock) {
                Ok(reply) => {
                    self.save_session();
                    peer.reply(reply);
                }
                Err(error) => {
                    self.last = error;
                    peer.reply(json!({"error":self.last}));
                }
            },
            "pause" | "resume" | "toggle" => {
                let paused = match options.command.as_str() {
                    "pause" => true,
                    "resume" => false,
                    _ => !self.manual,
                };
                self.pause(paused, clock);
                self.save_session();
                peer.reply(json!({"ok":true}));
            }
            "retry" => {
                self.engine.retry();
                self.save_session();
                peer.reply(json!({"ok":true}));
            }
            "stop" => {
                self.quit = true;
                self.save_session();
                peer.reply(json!({"ok":true}));
            }
            _ => {
                self.last = format!(
                    "{} is not supported by this Windows daemon",
                    options.command
                );
                peer.reply(json!({"error":self.last}));
            }
        }
    }
    /// Tick -> wait -> accept at most one request. Bounded acceptance avoids
    /// starving rendering when the listener's manual-reset event stays set.
    pub fn iteration(
        &mut self,
        clock: &mut dyn FnMut() -> Stamp,
        accept: &mut impl FnMut() -> Result<Option<(P, Options)>, String>,
    ) -> Result<bool, String> {
        self.iteration_inner(clock, accept, None)
    }

    fn iteration_inner(
        &mut self,
        clock: &mut dyn FnMut() -> Stamp,
        accept: &mut impl FnMut() -> Result<Option<(P, Options)>, String>,
        tray: Option<&mut TrayLoop<'_, P>>,
    ) -> Result<bool, String> {
        if self.quit {
            return Ok(false);
        }
        self.sync_power(clock);
        let mut tray = tray;
        if let Some(t) = tray.as_mut() {
            t.poll(self, clock);
        }
        if self.quit {
            return Ok(false);
        }
        let mut delay = self.media_tick(clock)?;
        if let Some(t) = tray {
            delay = delay.min(t.wait_limit(clock()));
        }
        let running = self.engine.dispatch(delay)?;
        if running {
            if let Some((p, o)) = accept()? {
                self.command(p, o, clock);
            }
        } else {
            self.quit = true;
        }
        Ok(!self.quit)
    }
    pub fn shutdown(&mut self) {
        if !self.stopped {
            self.quit = true;
            self.stopped = true;
            self.engine.stop();
            self.cancel_selection("Daemon stopped");
        }
    }
}
/// Internal tray state/actions; no request is sent over the external listener.
pub trait TrayPort {
    fn take_command(&mut self) -> Option<&'static str>;
    fn update(&mut self, status: &Value);
}

struct TrayLoop<'a, P> {
    port: &'a mut dyn TrayPort,
    peer: &'a mut dyn FnMut() -> P,
    due_ns: Stamp,
}

impl<P: Peer> TrayLoop<'_, P> {
    const REFRESH_NS: Stamp = 500_000_000;

    fn poll<E: Engine, L: PathLookup>(
        &mut self,
        daemon: &mut Daemon<E, P, L>,
        clock: &mut dyn FnMut() -> Stamp,
    ) {
        if let Some(action) = self.port.take_command() {
            // Only the pinned tray actions are trusted at this boundary. A
            // no-reply peer stays classified as a user action, not rotation.
            if matches!(action, "pause" | "resume" | "prev" | "next" | "retry" | "stop") {
                if let Ok(options) = Options::parse_for(&[action.to_owned()], true) {
                    daemon.command((self.peer)(), options, clock);
                }
            }
        }
        if clock() >= self.due_ns {
            self.port.update(&daemon.status());
            self.due_ns = clock().saturating_add(Self::REFRESH_NS);
        }
    }

    fn wait_limit(&self, stamp: Stamp) -> i32 {
        let remaining = self.due_ns.saturating_sub(stamp).clamp(0, Self::REFRESH_NS);
        ((remaining + 999_999) / 1_000_000) as i32
    }
}

pub fn run_with_tray<E: Engine, P: Peer, L: PathLookup>(
    daemon: &mut Daemon<E, P, L>,
    mut clock: impl FnMut() -> Stamp,
    mut accept: impl FnMut() -> Result<Option<(P, Options)>, String>,
    mut quit: impl FnMut() -> bool,
    port: &mut dyn TrayPort,
    mut peer: impl FnMut() -> P,
) -> Result<(), String> {
    let mut tray = TrayLoop { port, peer: &mut peer, due_ns: 0 };
    let result = (|| {
        while !quit() && daemon.iteration_inner(&mut clock, &mut accept, Some(&mut tray))? {}
        Ok(())
    })();
    daemon.shutdown();
    result
}

/// Centralized cleanup for host shutdown, IPC exit, daemon stop and loop failure.
pub fn run<E: Engine, P: Peer, L: PathLookup>(
    daemon: &mut Daemon<E, P, L>,
    mut clock: impl FnMut() -> Stamp,
    mut accept: impl FnMut() -> Result<Option<(P, Options)>, String>,
    mut quit: impl FnMut() -> bool,
) -> Result<(), String> {
    let result = (|| {
        while !quit() && daemon.iteration(&mut clock, &mut accept)? {}
        Ok(())
    })();
    daemon.shutdown();
    result
}


// Export the platform entry for the unified Windows CLI without moving the
// existing standalone daemon's behavior or process startup into a new binary.
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod windows;
