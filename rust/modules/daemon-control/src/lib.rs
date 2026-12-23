// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux daemon control messages and event-loop sequencing. Rendering is a caller.
#![cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]

use glyphfall_linux_client_bridge::decode_command;
use glyphfall_linux_transport::{xdg_path, Accepted, Listener, ServerPeer};
use glyphfall_wire::{encode_error, Transport};
use glyphwall_settings::{parse_config, parse_settings, Options, Settings};
use std::{
    ffi::c_int,
    fs,
    os::fd::{AsRawFd, RawFd},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

pub mod status;

pub trait ReplyPeer: Clone {
    /// Write an already-serialized envelope. The wire codec owns JSON framing.
    fn reply(&self, serialized: &[u8]);
}
impl ReplyPeer for Arc<ServerPeer> {
    fn reply(&self, serialized: &[u8]) {
        ServerPeer::reply(self, serialized);
    }
}
pub enum Event<P> {
    Empty,
    Packet { peer: P, bytes: Vec<u8> },
    Failed { peer: P, message: String },
}
pub trait Control {
    type Peer: ReplyPeer;
    fn raw_fd(&self) -> RawFd;
    fn accept_one(&self) -> Event<Self::Peer>;
}
impl Control for Listener {
    type Peer = Arc<ServerPeer>;
    fn raw_fd(&self) -> RawFd {
        self.as_raw_fd()
    }
    fn accept_one(&self) -> Event<Self::Peer> {
        match Listener::accept_one(self) {
            Accepted::Empty => Event::Empty,
            Accepted::Packet { peer, bytes } => Event::Packet {
                peer: Arc::new(peer),
                bytes,
            },
            Accepted::Error { peer, message } => Event::Failed {
                peer: Arc::new(peer),
                message,
            },
        }
    }
}
#[derive(Default)]
pub struct Quit(AtomicBool);
impl Quit {
    pub fn request(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn requested(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Implemented by the engine/desktop pair. It can hold a selection reply
/// until prepare/commit, and is responsible for engine-specific last_error.
pub trait Engine<P: ReplyPeer> {
    fn start(&mut self, options: &Options) -> Result<(), String>;
    fn tick(&mut self, quit: &Quit) -> Result<i32, String>;
    fn dispatch_desktop(&mut self, listener_fd: RawFd, timeout_ms: i32) -> Result<(), String>;
    fn command(&mut self, peer: P, options: Options, quit: &Quit) -> Result<(), String>;
}

pub fn serve_one<C: Control>(control: &C, engine: &mut impl Engine<C::Peer>, quit: &Quit) {
    match control.accept_one() {
        Event::Empty => {}
        Event::Failed { peer, message } => peer.reply(&encode_error(&message)),
        Event::Packet { peer, bytes } => {
            if let Err(message) = decode_command(Transport::LinuxSeqpacket, &bytes)
                .and_then(|options| engine.command(peer.clone(), options, quit))
            {
                peer.reply(&encode_error(&message));
            }
        }
    }
}

/// Match the original tick -> desktop dispatch -> accept-one order. In
/// particular, an exit during tick suppresses dispatch; an exit during
/// desktop dispatch still allows that iteration's accept-one.
pub fn run_loop<C: Control>(
    control: &C,
    engine: &mut impl Engine<C::Peer>,
    quit: &Quit,
    mut signal_pending: impl FnMut() -> bool,
) -> Result<(), String> {
    while !quit.requested() && !signal_pending() {
        let timeout = engine.tick(quit)?;
        if quit.requested() || signal_pending() {
            break;
        }
        engine.dispatch_desktop(control.raw_fd(), timeout)?;
        serve_one(control, engine, quit);
    }
    Ok(())
}

pub fn load_defaults_at(file: &Path, options: &Options) -> Result<Settings, String> {
    let mut defaults = Settings::default();
    if file.try_exists().map_err(|e| e.to_string())? {
        let config = fs::read(file).map_err(|e| e.to_string())?;
        let config = serde_json::from_slice(&config).map_err(|e| e.to_string())?;
        defaults = parse_config(&config).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    parse_settings(&options.values, defaults)
}

static SIGNAL_PENDING: AtomicBool = AtomicBool::new(false);
static SIGNAL_OWNER: AtomicBool = AtomicBool::new(false);
extern "C" fn signal_stop(_: c_int) {
    SIGNAL_PENDING.store(true, Ordering::Relaxed);
}
extern "C" {
    fn signal(signal: c_int, disposition: usize) -> usize;
}
struct SignalGuard {
    interrupt: usize,
    terminate: usize,
}
impl SignalGuard {
    fn install() -> Result<Self, String> {
        if SIGNAL_OWNER.swap(true, Ordering::Acquire) {
            return Err("A Glyphfall daemon signal handler is already installed".into());
        }
        SIGNAL_PENDING.store(false, Ordering::Relaxed);
        let handler = signal_stop as *const () as usize;
        let interrupt = unsafe { signal(2, handler) };
        if interrupt == usize::MAX {
            SIGNAL_OWNER.store(false, Ordering::Release);
            return Err(format!(
                "Install SIGINT handler: {}",
                std::io::Error::last_os_error()
            ));
        }
        let terminate = unsafe { signal(15, handler) };
        if terminate == usize::MAX {
            let error = std::io::Error::last_os_error();
            unsafe {
                signal(2, interrupt);
            }
            SIGNAL_OWNER.store(false, Ordering::Release);
            return Err(format!("Install SIGTERM handler: {error}"));
        }
        Ok(Self {
            interrupt,
            terminate,
        })
    }
}
impl Drop for SignalGuard {
    fn drop(&mut self) {
        unsafe {
            signal(15, self.terminate);
            signal(2, self.interrupt);
        }
        SIGNAL_OWNER.store(false, Ordering::Release);
    }
}

/// Native same-process daemon entry. This needs a real wallpaper engine and a
/// suitable desktop. It never forks or spawns a separate process itself.
pub fn daemon_with_factory<E: Engine<Arc<ServerPeer>>>(
    options: &Options,
    root: &Path,
    build_engine: impl FnOnce(&str, &Path, Settings) -> Result<E, String>,
    report_start: impl FnOnce(&E),
) -> Result<(), String> {
    let settings = load_defaults_at(&xdg_path(false)?, options)?;
    let listener = Listener::open()?;
    let mut engine = build_engine(options.get("backend", "auto"), root, settings)?;
    let _signals = SignalGuard::install()?;
    report_start(&engine);
    engine.start(options)?;
    run_loop(&listener, &mut engine, &Quit::default(), || {
        SIGNAL_PENDING.load(Ordering::Relaxed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    extern "C" {
        fn raise(sig: c_int) -> c_int;
    }
    #[test]
    fn process_signals_set_stop_and_previous_handlers_are_restored() {
        // This crate's single unit test runs in its own executable; never send
        // signals to a desktop, daemon or unrelated process.
        let old_interrupt = unsafe { signal(2, 1) };
        let old_terminate = unsafe { signal(15, 1) };
        assert_ne!(old_interrupt, usize::MAX);
        assert_ne!(old_terminate, usize::MAX);
        let guard = SignalGuard::install().unwrap();
        assert!(SignalGuard::install().is_err());
        assert!(!SIGNAL_PENDING.load(Ordering::Relaxed));
        assert_eq!(unsafe { raise(2) }, 0);
        assert!(SIGNAL_PENDING.swap(false, Ordering::Relaxed));
        assert_eq!(unsafe { raise(15) }, 0);
        assert!(SIGNAL_PENDING.load(Ordering::Relaxed));
        drop(guard);
        assert_eq!(unsafe { signal(2, old_interrupt) }, 1);
        assert_eq!(unsafe { signal(15, old_terminate) }, 1);
    }
}
