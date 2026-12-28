// SPDX-License-Identifier: GPL-3.0-or-later
use crate::power::{
    desktop::{normalize_rules, win as survey},
    win::{system_sample, Watcher},
    Monitor, Profile, Update,
};
use crate::{run as daemon_loop, run_with_tray, validate, Daemon, Engine, PathLookup, Snapshot, Stamp, TrayPort};
use glyphfall_windows_tray_host::{Mode as TrayMode, Status as TrayStatus, WindowsTray};
use core::ffi::c_void;
use glyphfall_offscreen::{gl::Offscreen, scene};
use glyphfall_playlist::Playlist;
use glyphfall_primary_engine as engine;
use glyphfall_primary_engine::{native::GpuMedia, Decision, Display, Output};
use glyphfall_win_present::{
    native::{BgraFrame, Native},
    Presentation,
};
use glyphfall_wire::win_listener::{Peer, PipeListener};
use glyphwall_settings::{parse_config, parse_settings, Options, Settings};
use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, BorrowedHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

const CONFIG_CAP: u64 = 64 * 1024;
static QUIT: AtomicBool = AtomicBool::new(false);
type Handle = *mut c_void;
#[link(name = "kernel32")]
extern "system" {
    fn SetConsoleCtrlHandler(
        callback: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn SHGetFolderPathW(hwnd: Handle, csidl: i32, token: Handle, flags: u32, path: *mut u16)
        -> i32;
}
unsafe extern "system" fn console_event(kind: u32) -> i32 {
    if matches!(kind, 0 | 1) {
        QUIT.store(true, Ordering::Relaxed);
        1
    } else {
        0
    }
}
struct CtrlGuard;
impl CtrlGuard {
    fn install() -> Result<Self, String> {
        if unsafe { SetConsoleCtrlHandler(Some(console_event), 1) } == 0 {
            return Err(format!(
                "Cannot install daemon stop handler: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self)
    }
}
impl Drop for CtrlGuard {
    fn drop(&mut self) {
        unsafe { SetConsoleCtrlHandler(Some(console_event), 0) };
    }
}

enum Reply { Pipe(Peer), Tray }
impl crate::Peer for Reply {
    fn reply(self, r: Value) {
        if let Self::Pipe(peer) = self { peer.reply_json(&r); }
    }
}
fn located_local_drive(p: &Path) -> bool {
    p.is_absolute()
        && matches!(p.components().next(),
        Some(Component::Prefix(first)) if matches!(first.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
}
struct LocalFiles;
impl PathLookup for LocalFiles {
    fn regular_canonical(&self, text: &str) -> Result<PathBuf, String> {
        let p = Path::new(text);
        // The native FFmpeg module supplies descriptor-only input. Reject non-drive
        // path forms here as well; UNC/device namespaces aren't this command subset.
        if !located_local_drive(p) || !p.is_file() {
            return Err(format!("No regular local file: {text}"));
        }
        let canonical = fs::canonicalize(p).map_err(|e| format!("{text}: {e}"))?;
        if !located_local_drive(&canonical) || !canonical.is_file() {
            return Err(format!("No regular local file: {text}"));
        }
        Ok(canonical)
    }
    fn list_folder(&self, path: &str) -> Result<Playlist, String> {
        let raw = Path::new(path);
        if !located_local_drive(raw) || !raw.is_dir() {
            return Err(format!("Expected wallpaper directory: {path}"));
        }
        let canonical = fs::canonicalize(raw).map_err(|e| format!("{path}: {e}"))?;
        if !located_local_drive(&canonical) {
            return Err(format!("Expected wallpaper directory: {path}"));
        }
        let mut deck = Playlist::default();
        deck.open(&canonical)?;
        Ok(deck)
    }
    fn folder_from_file(&self, path: &str) -> Result<Playlist, String> {
        self.regular_canonical(path)?;
        let raw = Path::new(path);
        let dir = raw
            .parent()
            .ok_or("The selected file is missing from its folder")?;
        let canonical = fs::canonicalize(dir).map_err(|e| format!("{path}: {e}"))?;
        if !located_local_drive(&canonical) {
            return Err(format!("Expected wallpaper directory: {}", dir.display()));
        }
        let mut deck = Playlist::default();
        deck.open_at(raw)?;
        Ok(deck)
    }
}
fn resource_root() -> Result<PathBuf, String> {
    if let Some(override_path) = env::var_os("GLYPHFALL_ROOT") {
        return Ok(override_path.into());
    }
    Ok(env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Cannot locate executable")?
        .to_owned())
}
fn config_path() -> Result<PathBuf, String> {
    // Use exactly the same validated scope as the listener and picker.
    if let Some(root) = glyphfall_wire::win_client::test_home_dir().map_err(|e| e.to_string())? {
        return Ok(root.join("config.json"));
    }
    let mut raw = [0u16; 260];
    let hr = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            0x1c,
            std::ptr::null_mut(),
            0,
            raw.as_mut_ptr(),
        )
    };
    if hr < 0 {
        return Err("Cannot locate LocalAppData".into());
    }
    let end = raw
        .iter()
        .position(|c| *c == 0)
        .ok_or("Cannot locate LocalAppData")?;
    let dir = PathBuf::from(std::ffi::OsString::from_wide(&raw[..end]));
    Ok(dir.join("Glyphfall").join("config.json"))
}
fn load_settings(o: &Options) -> Result<Settings, String> {
    let cfg = config_path()?;
    let mut defaults = Settings::default();
    match fs::File::open(&cfg) {
        Ok(f) => {
            let mut bytes = Vec::new();
            f.take(CONFIG_CAP + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() as u64 > CONFIG_CAP {
                return Err("Glyphfall config exceeds 64 KiB".into());
            }
            let j =
                serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", cfg.display()))?;
            defaults = parse_config(&j).map_err(|e| format!("{}: {e}", cfg.display()))?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", cfg.display())),
    }
    parse_settings(&o.values, defaults)
}
struct NativeDisplay {
    desktop: Presentation<Native>,
    #[cfg(feature = "direct-wgl")]
    direct: bool,
    last_output: Option<(i32, i32)>,
    present_ms: f64,
}
impl NativeDisplay {
    fn new() -> Result<Self, String> {
        Ok(Self {
            desktop: Presentation::desktop()?,
            #[cfg(feature = "direct-wgl")]
            direct: env::var_os("GLYPHFALL_DIRECT").as_deref() == Some(std::ffi::OsStr::new("1")),
            last_output: None,
            present_ms: 0.,
        })
    }
}
impl Display<scene::Scene<'_>> for NativeDisplay {
    fn output(&mut self) -> Output {
        let o = self.desktop.outputs();
        self.last_output = Some(o.size);
        Output {
            size: o.size,
            ready: o.ready,
            generation: self.desktop.generation(),
        }
    }
    fn begin(&mut self) {
        self.desktop.begin();
    }
    fn submit(&mut self, s: &scene::Scene<'_>, size: (i32, i32)) -> Result<(), String> {
        #[cfg(feature = "direct-wgl")]
        if self.direct {
            return self.desktop.submit(size, BgraFrame::Direct {
                draw: &mut || s.blit_current_backbuffer(),
                fallback: &mut |out| s.bgra_readback_into(out),
            });
        }
        self.desktop.submit(
            size,
            BgraFrame::Readback(&mut |out| s.bgra_readback_into(out)),
        )
    }
    fn present(&mut self) -> f64 {
        let start = Instant::now();
        self.desktop.present();
        self.present_ms = start.elapsed().as_secs_f64() * 1000.;
        self.present_ms
    }
    fn idle(&mut self) {
        self.desktop.platform.release_readback();
    }
    fn hide(&mut self) {
        self.desktop.hide();
    }
    fn retry(&mut self) {
        self.desktop.retry();
    }
}
struct Runtime<'g, 'ipc> {
    e: engine::Engine<GpuMedia<'g>, NativeDisplay>,
    event: BorrowedHandle<'ipc>,
    gpu: String,
    fps: f64,
    shown: Option<Stamp>,
    watch: Watcher,
    monitor: Monitor,
    profile: Profile,
}
fn engine_settings(s: Settings) -> engine::Settings {
    engine::Settings {
        fps: f64::from(s.fps),
        effect: match s.effect {
            glyphwall_settings::Effect::Fall => engine::Effect::Fall,
            glyphwall_settings::Effect::Wipe => engine::Effect::Wipe,
            glyphwall_settings::Effect::None => engine::Effect::None,
        },
        duration_ms: s.duration_ms,
        start_cols: s.start_cols,
        cols: s.cols,
        max_cols: s.max_cols,
        rtl: s.rtl,
        mono: s.mono,
        contain: s.contain,
        spaces: s.spaces,
        seed: s.seed,
    }
}
impl Engine for Runtime<'_, '_> {
    fn power_decision(&mut self, clock: &mut dyn FnMut() -> Stamp, manual: bool) -> Decision {
        let now = clock();
        self.monitor.evaluate_with_desktop(
            now,
            manual,
            self.watch.signals(now),
            system_sample,
            || match self.profile.poll() {
                Update::Replace(policy) => Update::Replace(normalize_rules(policy, survey::key)),
                update => update,
            },
            survey::sample,
        )
    }
    fn tick(
        &mut self,
        clock: &mut dyn FnMut() -> Stamp,
        decision: &Decision,
    ) -> Result<i32, String> {
        let frames = self.e.frames;
        let stamp = clock();
        let timeout = self.e.tick(clock, decision)?;
        if frames != self.e.frames {
            if !decision.paused {
                if let Some(prev) = self.shown {
                    if stamp > prev {
                        let fps = 1e9 / (stamp - prev) as f64;
                        self.fps = if self.fps > 0. {
                            0.85 * self.fps + 0.15 * fps
                        } else {
                            fps
                        };
                    }
                }
            }
            self.shown = Some(stamp);
        }
        Ok(timeout)
    }
    fn dispatch(&mut self, delay_ms: i32) -> Result<bool, String> {
        // The BorrowedHandle is tied to the listener and thus remains live
        // throughout the wait. No raw export or weaker security endpoint.
        unsafe {
            self.e
                .display
                .desktop
                .dispatch(self.event.as_raw_handle() as usize, delay_ms)
        }
    }
    fn set(&mut self, p: &Path, s: Settings, id: u64) -> Result<(), String> {
        self.e.set_request(p, engine_settings(s), false, id)
    }
    fn set_restoring(&mut self, p: &Path, s: Settings, id: u64) -> Result<(), String> {
        self.e.set_request(p, engine_settings(s), true, id)
    }
    fn initialize_output(&mut self) {
        self.e.display.output();
    }

    fn adjust(&mut self, s: Settings, clock: &mut dyn FnMut() -> Stamp) -> Result<(), String> {
        self.e.adjust(engine_settings(s), clock)
    }
    fn cancel_pending(&mut self) {
        self.e.cancel_pending();
    }
    fn pending(&self) -> bool {
        self.e.pending()
    }
    fn selection_revision(&self) -> u64 {
        self.e.selection_revision()
    }
    fn media_error(&self) -> &str {
        &self.e.last_error
    }
    fn snapshot(&self) -> Snapshot {
        let (phase, width) = self
            .e
            .current_scene()
            .map(|scene| {
                let s = &scene.state;
                let mix = f64::from(s.mix);
                (
                    s.phase,
                    (f64::from(s.a).powf(1. - mix) * f64::from(s.b).powf(mix)).round() as i32,
                )
            })
            .unwrap_or(("stopped", 0));
        Snapshot {
            size: self.e.display.last_output,
            gpu: self.gpu.clone(),
            phase,
            width,
            fps: if self.e.settled_still() { 0. } else { self.fps },
            frames: self.e.frames,
            missed: self.e.late,
            present_ms: self.e.display.present_ms,
            pts: self.e.position().unwrap_or(0.),
            visible: self.e.display.desktop.visible(),
            host_error: self.e.display.desktop.error().into(),
        }
    }
    fn retry(&mut self) {
        self.e.retry();
    }
    fn stop(&mut self) {
        self.e.stop();
    }
}
pub fn run() -> Result<(), String> {
    let args = env::args_os()
        .skip(1)
        .map(|s| {
            s.into_string()
                .map_err(|_| "Expected Unicode arguments".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let o = Options::parse(&args)?;
    run_resolved(&o, resource_root)
}

/// Enter the existing daemon with validated CLI options and already-resolved
/// asset root. The endpoint scope and rendering/event loop do not change.
pub fn run_options(o: &Options, root: PathBuf) -> Result<(), String> {
    run_resolved(o, || Ok(root))
}
fn run_resolved(o: &Options, root: impl FnOnce() -> Result<PathBuf, String>) -> Result<(), String> {
    if o.command != "daemon" {
        return Err("Usage: glyphfall-windows-daemon daemon [--backend windows]".into());
    }
    if !matches!(o.get("backend", "auto"), "auto" | "windows") {
        return Err("Expected backend auto or windows".into());
    }
    let listener = PipeListener::bind(validate).map_err(|e| e.to_string())?;
    let defaults = load_settings(o)?;
    let root = root()?;
    let display = NativeDisplay::new()?;
    let gl = Offscreen::new()?;
    let mut e = engine::Engine::new(GpuMedia { gl: &gl, root }, display);
    if let Some(path) = env::var_os("GLYPHFALL_TRACE") {
        e.open_trace(Path::new(&path))?;
    }
    let runtime = Runtime {
        e,
        event: listener.ready_event(),
        gpu: gl.renderer(),
        fps: 0.,
        shown: None,
        watch: Watcher::new(),
        monitor: Monitor::default(),
        profile: Profile::new(config_path()?.with_file_name("performance.json")),
    };
    let mut daemon = Daemon::new(runtime, LocalFiles, defaults);
    let _stop = CtrlGuard::install()?;
    eprintln!("glyphfall: windows / {}", gl.renderer());
    let start = Instant::now();
    let dir = config_path()?
        .parent()
        .ok_or("Cannot locate daemon state directory")?
        .to_path_buf();
    let state = crate::state::Store::at(dir)?;
    daemon.load_startup(state, o.has("restore"), &mut || {
        start.elapsed().as_nanos() as i64
    });
    let clock = || start.elapsed().as_nanos() as i64;
    let accept = || {
        listener
            .accept_one()
            .map(|r| r.map(|p| (Reply::Pipe(p.peer), p.options)))
            .map_err(|e| e.to_string())
    };
    let quit = || QUIT.load(Ordering::Relaxed);
    // This native entry only accepts the Windows desktop backend; the
    // diagnostic path does not enter it. GF_TEST_HOME is suppressed in the host.
    match WindowsTray::start(TrayMode::Daemon) {
        Ok(Some(mut tray)) => run_with_tray(
            &mut daemon, clock, accept, quit, &mut tray, || Reply::Tray,
        ),
        Ok(None) => daemon_loop(&mut daemon, clock, accept, quit),
        Err(error) => {
            eprintln!("glyphfall: cannot start tray: {error}");
            daemon_loop(&mut daemon, clock, accept, quit)
        }
    }
}

fn status_bytes<'a>(status: &'a Value, key: &str) -> &'a [u8] {
    status[key].as_str().unwrap_or_default().as_bytes()
}

impl TrayPort for WindowsTray {
    fn take_command(&mut self) -> Option<&'static str> {
        WindowsTray::take_command(self)
    }

    fn update(&mut self, status: &Value) {
        WindowsTray::update(self, TrayStatus {
            reason: status_bytes(status, "reason"),
            host_error: status_bytes(status, "host_error"),
            last_error: status_bytes(status, "last_error"),
            manual_paused: status["manual_paused"].as_bool().unwrap_or_default(),
            paused: status["paused"].as_bool().unwrap_or_default(),
            playlist_count: status["playlist_count"].as_u64().unwrap_or_default()
                .min(i32::MAX as u64) as i32,
        });
    }
}

#[cfg(test)]
mod scope_tests {
    #[test]
    #[ignore = "requires an isolated absolute GF_TEST_HOME"]
    fn configuration_obeys_the_pipe_namespace() {
        let home = std::path::PathBuf::from(std::env::var_os("GF_TEST_HOME").unwrap());
        assert!(home.is_absolute());
        let result = super::config_path();
        if cfg!(feature = "windows-test-home") {
            assert_eq!(result.unwrap(), home.join("config.json"));
        } else {
            assert!(result.unwrap_err().contains("windows-test-home"));
        }
    }
}
