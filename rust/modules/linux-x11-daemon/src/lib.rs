// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux wallpaper tick and direct GL presentation through an output host.
pub mod commands;
pub mod native_host;
mod trace;
use glyphfall_linux_daemon_control::{
    status::{Playback as StatusPlayback, Screen as StatusScreen, Stage as StatusStage, Status},
    Engine, Quit, ReplyPeer,
};
use glyphfall_linux_engine_state::{Backend, EngineState, Timestamp};
use glyphfall_linux_headless_engine::{Mode, NativeBackend, NativeEngine};
use glyphfall_offscreen::{gl::Offscreen, scene::Effect};
use glyphfall_x11::{desktop_egl::DesktopEgl, X11};
use glyphwall_settings::{Options, Settings};
pub use native_host::NativeHost;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    os::fd::RawFd,
    path::PathBuf,
    rc::Rc,
    time::Instant,
};
#[derive(Clone, Debug)]
pub struct Output {
    pub name: String,
    pub size: [i32; 2],
    pub ready: bool,
}
pub trait Host {
    fn outputs(&self) -> Result<Vec<Output>, String>;
    fn begin(&mut self, name: &str) -> Result<(), String>;
    fn present(&mut self, name: &str) -> Result<(), String>;
    fn dispatch(&mut self, fd: RawFd, timeout_ms: i32) -> Result<(), String>;
    fn name(&self) -> &'static str;
}
impl Host for X11<DesktopEgl> {
    fn outputs(&self) -> Result<Vec<Output>, String> {
        X11::outputs(self)
            .map(|x| {
                let name = String::from_utf8(x.name)
                    .map_err(|_| "Unsupported non-UTF-8 X11 output name".to_owned())?;
                Ok(Output {
                    name,
                    size: [x.w, x.h],
                    ready: x.ready,
                })
            })
            .collect()
    }
    fn begin(&mut self, name: &str) -> Result<(), String> {
        X11::begin(self, name.as_bytes())
    }
    fn present(&mut self, name: &str) -> Result<(), String> {
        X11::present(self, name.as_bytes())
    }
    fn dispatch(&mut self, fd: RawFd, timeout_ms: i32) -> Result<(), String> {
        X11::dispatch(self, fd, timeout_ms)
    }
    fn name(&self) -> &'static str {
        "x11"
    }
}

#[derive(Default)]
struct Measures {
    fps: f64,
    present_ms: f64,
    frames: u64,
    late: u64,
}

pub struct Runtime<'g, H: Host, P: ReplyPeer> {
    // Drop scene/shader/frame resources before the host destroys its EGL context.
    pub engine: NativeEngine<'g, P>,
    pub host: H,
    trace: Option<trace::Trace<std::fs::File>>,
    measures: BTreeMap<String, Measures>,
    clock: Instant,
    gpu: String,
}
impl<'g, H: Host, P: ReplyPeer> Runtime<'g, H, P> {
    pub fn new(
        host: H,
        context: &'g Offscreen,
        root: PathBuf,
        defaults: Settings,
        mode: Mode,
    ) -> Self {
        Self {
            engine: EngineState::new(NativeBackend::new(context, root, mode), defaults),
            host,
            trace: None,
            measures: BTreeMap::new(),
            clock: Instant::now(),
            gpu: context.renderer(),
        }
    }
    pub fn open_trace(&mut self, file: PathBuf) -> Result<(), String> {
        self.trace = Some(trace::Trace::open(&file)?);
        Ok(())
    }
    pub fn renderer_name(&self) -> &str {
        &self.gpu
    }
    pub fn snapshot(&self) -> Value {
        let screens = self
            .engine
            .screens
            .iter()
            .map(|(name, s)| {
                let playback = s.source.as_ref().map(|p| {
                    let p = p.borrow();
                    let still = p.stream.borrow().still();
                    StatusPlayback {
                        settings: p.settings,
                        source: p.path.to_string_lossy().into_owned(),
                        id: p.id,
                        still: Some(still),
                    }
                });
                let stage = s.scene.as_ref().map(|scene| {
                    let g = &scene.scene.state;
                    StatusStage {
                        a: g.a,
                        b: g.b,
                        mix: g.mix,
                        t: g.t,
                        phase: g.phase.into(),
                    }
                });
                let measures = self.measures.get(name);
                (
                    name.clone(),
                    StatusScreen {
                        size: s.size,
                        playback,
                        stage,
                        fps: measures.map_or(0., |m| m.fps),
                        present_ms: measures.map_or(0., |m| m.present_ms),
                        frames: measures.map_or(0, |m| m.frames),
                        late: measures.map_or(0, |m| m.late),
                        picture_pts: s.picture.as_ref().map(|x| x.pts),
                        position: 0.,
                    },
                )
            })
            .collect();
        let e = &self.engine;
        Status {
            screens,
            backend: self.host.name().into(),
            gpu: Some(self.gpu.clone()),
            paused: e.paused,
            manual_paused: e.manual,
            pending: e.pending.as_ref().map_or_else(String::new, |r| {
                r.next.borrow().path.to_string_lossy().into_owned()
            }),
            request_id: e.request,
            last_error: e.last_error.clone(),
            playlist: e.playlist.directory().to_string_lossy().into_owned(),
            playlist_count: e.playlist.files().len(),
            playlist_active: e.playlist_settings.is_some(),
            playlist_index: e.playlist.index(),
            playlist_output: e.playlist_output.clone(),
            interval_minutes: e.playlist_minutes,
            ..Status::default()
        }
        .snapshot()
    }
    pub fn tick_native(&mut self) -> Result<i32, String> {
        let clock = self.clock;
        self.tick_with_clock(|| wall(&clock))
    }
    /// Clock injection exercises the production tick without sleeping or
    /// perturbing the output presentation ordering.
    pub fn tick_with_clock(&mut self, now: impl Fn() -> Timestamp) -> Result<i32, String> {
        let manual = self.engine.manual;
        self.engine.pause(manual, now());
        let outputs = self.host.outputs()?;
        let geometry = outputs
            .iter()
            .map(|x| (x.name.clone(), x.size))
            .collect::<Vec<_>>();
        self.engine.update_outputs_with_clock(&geometry, &now)?;
        self.measures
            .retain(|name, _| outputs.iter().any(|x| &x.name == name));
        let mut delay = self.engine.rotation_and_prepare_with_clock(&now);
        let stamp = self.engine.now(now());
        for output in outputs.iter().filter(|x| x.ready) {
            let s = self
                .engine
                .screens
                .get_mut(&output.name)
                .expect("current output");
            let (Some(source), Some(scene)) = (&s.source, &mut s.scene) else {
                continue;
            };
            let p = source.borrow();
            let done = scene.scene.state.t >= 2.8;
            if !s.dirty && (self.engine.paused || (done && p.stream.borrow().still())) {
                continue;
            }
            if s.due <= stamp || s.dirty {
                let age = seconds(p.origin, stamp);
                let elapsed = if s.dirty && scene.scene.effect() != Effect::None && age < 0.002 {
                    0.
                } else {
                    age.max(0.)
                };
                let frame = match (self.engine.paused, &s.picture) {
                    (true, Some(f)) => Some(f.clone()),
                    _ => self.engine.backend.frame(&p.stream, elapsed)?,
                };
                if let Some(error) = self.engine.backend.stream_error(&p.stream) {
                    self.engine.last_error = error;
                    continue;
                }
                let Some(frame) = frame else {
                    // A real worker may not have published its first sample.
                    delay = delay.min(4);
                    continue;
                };
                let changed = s
                    .picture
                    .as_ref()
                    .is_none_or(|prev| !Rc::ptr_eq(&prev.picture, &frame.picture));
                let mut hz = f64::from(p.settings.fps);
                let stream_fps = p.stream.borrow().fps();
                if done && !s.dirty && stream_fps > 0. {
                    hz = hz.min(stream_fps);
                }
                let period = 1. / hz;
                let m = self.measures.entry(output.name.clone()).or_default();
                if s.dirty || !done || changed {
                    let dispatch = Instant::now();
                    self.host.begin(&output.name)?;
                    let animation = seconds(s.transition_origin, stamp).max(0.);
                    scene.scene.draw(
                        frame.picture.clone(),
                        if s.dirty && animation < 0.002 {
                            0.
                        } else {
                            animation
                        },
                    )?;
                    scene.scene.blit_current_backbuffer()?;
                    let start = Instant::now();
                    self.host.present(&output.name)?;
                    m.present_ms = start.elapsed().as_secs_f64() * 1000.;
                    if !s.dirty && stamp > s.shown {
                        let rate = 1. / seconds(s.shown, stamp);
                        m.fps = if m.fps > 0. {
                            0.85 * m.fps + 0.15 * rate
                        } else {
                            rate
                        };
                    }
                    if let Some(f) = &mut self.trace {
                        f.frame(trace::Frame {
                            output: &output.name,
                            id: p.id,
                            elapsed,
                            phase: scene.scene.state.phase,
                            pts: frame.pts,
                            interval_ms: if s.dirty { 0. } else { 1000. * seconds(s.shown, stamp) },
                            submit_ms: 1000. * start.duration_since(dispatch).as_secs_f64(),
                            swap_ms: m.present_ms,
                            missed: if s.dirty { 0 } else { missed(s.due, stamp, period) },
                        });
                    }
                    s.shown = stamp;
                    m.frames = m.frames.wrapping_add(1);
                    s.picture = Some(frame);
                }
                if s.dirty {
                    s.due = stamp;
                }
                let skipped = missed(s.due, stamp, period);
                m.late = m.late.wrapping_add(skipped as u64);
                s.due += ((1. + f64::from(skipped)) * period * 1e9) as Timestamp;
                s.dirty = false;
            }
            if !(self.engine.paused || (scene.scene.state.t >= 2.8 && p.stream.borrow().still())) {
                delay = delay.min((seconds(now(), s.due) * 1000.).ceil().max(0.) as i32);
            }
        }
        Ok(delay)
    }
    pub fn issue_at(
        &mut self,
        peer: P,
        options: Options,
        quit: &Quit,
        time: Timestamp,
    ) -> Result<(), String> {
        self.issue_with_clock(peer, options, quit, || time)
    }
    fn issue_with_clock(
        &mut self,
        peer: P,
        options: Options,
        quit: &Quit,
        clock: impl Fn() -> Timestamp,
    ) -> Result<(), String> {
        let result = (|| {
            match options.command.as_str() {
                "status" => return send_json(&peer, &self.snapshot()),
                "rotation" => self.engine.rotation_command(&options, clock())?,
                "adjust" => self.engine.adjust_with_clock(&options, clock)?,
                "stop" => quit.request(),
                "pause" | "resume" | "toggle" => {
                    self.engine.manual_pause_command(&options.command, clock())?
                }
                _ => return self.engine.select(Some(peer), &options, clock()),
            }
            send_json(&peer, &json!({"ok":true}))
        })();
        if let Err(error) = &result {
            self.engine.last_error.clone_from(error);
        }
        result
    }
}
impl<H: Host, P: ReplyPeer> Engine<P> for Runtime<'_, H, P> {
    fn start(&mut self, _: &Options) -> Result<(), String> {
        Ok(())
    }
    fn tick(&mut self, _: &Quit) -> Result<i32, String> {
        self.tick_native()
    }
    fn dispatch_desktop(&mut self, fd: RawFd, timeout_ms: i32) -> Result<(), String> {
        self.host.dispatch(fd, timeout_ms)
    }
    fn command(&mut self, peer: P, options: Options, quit: &Quit) -> Result<(), String> {
        let origin = self.clock;
        self.issue_with_clock(peer, options, quit, || wall(&origin))
    }
}
fn seconds(a: Timestamp, b: Timestamp) -> f64 {
    (b - a) as f64 / 1e9
}
fn missed(due: Timestamp, stamp: Timestamp, period: f64) -> i32 {
    (seconds(due, stamp) / period).max(0.) as i32
}
fn wall(clock: &Instant) -> Timestamp {
    (clock.elapsed().as_nanos().min(i64::MAX as u128)) as Timestamp
}
fn send_json(peer: &impl ReplyPeer, data: &Value) -> Result<(), String> {
    peer.reply(&serde_json::to_vec(data).map_err(|e| e.to_string())?);
    Ok(())
}
