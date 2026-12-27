// SPDX-License-Identifier: GPL-3.0-or-later
//! Recovered bounded single-output Windows engine resource/cadence adapter.
pub mod native;
mod trace;
pub use glyphfall_policy_recovery::Decision;
pub type Size = (i32, i32);
pub type Stamp = i64;
const NS: f64 = 1_000_000_000.;
fn seconds(from: Stamp, to: Stamp) -> f64 {
    (to - from) as f64 / NS
}
fn after(at: Stamp, delta: f64) -> Stamp {
    at.saturating_add((delta * NS) as Stamp)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Fall,
    Wipe,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub fps: f64,
    pub effect: Effect,
    pub duration_ms: i32,
    pub start_cols: i32,
    pub cols: i32,
    pub max_cols: i32,
    pub rtl: bool,
    pub mono: bool,
    pub contain: bool,
    pub spaces: bool,
    pub seed: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            fps: 60.,
            effect: Effect::Fall,
            duration_ms: 5000,
            start_cols: 80,
            cols: 0,
            max_cols: 200,
            rtl: false,
            mono: false,
            contain: false,
            spaces: false,
            seed: 42,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Output {
    pub size: Size,
    pub ready: bool,
    pub generation: u64,
}
pub trait Backend {
    type Stream;
    type Frame: Clone;
    type Scene;
    fn open(&mut self, path: &std::path::Path, start: f64) -> Result<Self::Stream, String>;
    fn frame(&mut self, s: &mut Self::Stream, time: f64) -> Result<Option<Self::Frame>, String>;
    fn pts(&self, f: &Self::Frame) -> f64;
    fn same(&self, first: &Self::Frame, second: &Self::Frame) -> bool;
    fn still(&self, s: &Self::Stream) -> bool;
    fn fps(&self, s: &Self::Stream) -> f64;
    fn scene(
        &mut self,
        size: Size,
        frame: &Self::Frame,
        settings: Settings,
    ) -> Result<Self::Scene, String>;
    /// Change an existing scene atomically: on error retain the previous image.
    fn handoff(
        &mut self,
        scene: &mut Self::Scene,
        frame: &Self::Frame,
        settings: Settings,
    ) -> Result<(), String>;
    /// Read the commit timestamp after prepare, while retaining the existing
    /// scene and frame if preparation fails.
    fn adjust_at(
        &mut self,
        scene: &mut Self::Scene,
        frame: &Self::Frame,
        settings: Settings,
        clock: &mut dyn FnMut() -> Stamp,
    ) -> Result<Stamp, String> {
        self.handoff(scene, frame, settings)?;
        Ok(clock())
    }
    fn stage(&self, scene: &Self::Scene) -> f64;
    fn phase(&self, scene: &Self::Scene) -> &str;
    fn draw(
        &mut self,
        scene: &mut Self::Scene,
        frame: &Self::Frame,
        time: f64,
    ) -> Result<(), String>;
}
pub trait Display<S> {
    fn output(&mut self) -> Output;
    fn begin(&mut self);
    fn submit(&mut self, scene: &S, size: Size) -> Result<(), String>;
    /// Return the observed duration of the present call, in milliseconds.
    fn present(&mut self) -> f64;
    /// No new frame is needed. Release transient presentation scratch if supported.
    fn idle(&mut self);
    fn hide(&mut self);
    fn retry(&mut self);
}
struct Playback<S> {
    source: std::path::PathBuf,
    stream: Option<S>,
    settings: Settings,
    origin: Stamp,
    id: u64,
}
struct Pending<S> {
    source: std::path::PathBuf,
    stream: S,
    settings: Settings,
    restoring: bool,
    id: u64,
}
pub struct Engine<B: Backend, D: Display<B::Scene>> {
    pub backend: B,
    pub display: D,
    play: Option<Playback<B::Stream>>,
    pending: Option<Pending<B::Stream>>,
    attached: Option<(Size, B::Scene)>,
    picture: Option<B::Frame>,
    dirty: bool,
    generation: u64,
    paused: bool,
    frozen: Stamp,
    due: Stamp,
    origin: Stamp,
    retry_at: Stamp,
    position: f64,
    draw_effect: Effect,
    selection_revision: u64,
    trace: Option<trace::Trace>,
    shown: Stamp,
    pub last_error: String,
    pub frames: u64,
    pub late: u64,
}
#[derive(Clone, Copy, Debug)]
pub struct FramePlan {
    pub elapsed: f64,
    pub animation: f64,
    pub period: f64,
    pub skipped: i32,
    pub due: Stamp,
}
#[derive(Clone, Copy)]
pub struct FrameInput {
    pub dirty: bool,
    pub done: bool,
    pub effect: Effect,
    pub clock: Stamp,
    pub play_origin: Stamp,
    pub transition_origin: Stamp,
    pub due: Stamp,
    pub settings_fps: f64,
    pub policy_fps: u32,
    pub stream_fps: f64,
}
pub fn frame_plan(i: FrameInput) -> FramePlan {
    let age = seconds(i.play_origin, i.clock);
    let elapsed = if i.dirty && i.effect != Effect::None && age < 0.002_f64 {
        0.
    } else {
        age.max(0.)
    };
    let age = seconds(i.transition_origin, i.clock).max(0.);
    let animation = if i.dirty && age < 0.002_f64 { 0. } else { age };
    let mut hz = i.settings_fps;
    if i.policy_fps != 0 {
        hz = hz.min(f64::from(i.policy_fps));
    }
    if i.done && !i.dirty && i.stream_fps > 0. {
        hz = hz.min(i.stream_fps);
    }
    let period = 1. / hz;
    let due = if i.dirty { i.clock } else { i.due };
    let skipped = ((seconds(due, i.clock) / period) as i32).max(0);
    FramePlan {
        elapsed,
        animation,
        period,
        skipped,
        due: after(due, (1. + f64::from(skipped)) * period),
    }
}
pub fn next_delay(stamp: Stamp, due: Stamp, upper: i32) -> i32 {
    upper
        .min((seconds(stamp, due) * 1000.).ceil() as i32)
        .max(0)
}

/// Recover the pinned daemon's distinction between animation edits and
/// immediate ink, fit, density or cadence updates.
pub fn adjustment_draw_settings(old: Settings, mut next: Settings, paused: bool) -> Settings {
    if paused
        || (old.effect == next.effect
            && old.rtl == next.rtl
            && old.duration_ms == next.duration_ms
            && old.start_cols == next.start_cols
            && old.seed == next.seed)
    {
        next.effect = Effect::None;
    }
    next
}
fn valid_fps(settings: Settings) -> Result<(), String> {
    if !settings.fps.is_finite()
        || !(1. ..=240.).contains(&settings.fps)
        || settings.fps.fract() != 0.
    {
        Err("Expected integer FPS from 1 to 240".into())
    } else {
        Ok(())
    }
}

impl<B: Backend, D: Display<B::Scene>> Engine<B, D> {
    pub fn new(backend: B, display: D) -> Self {
        Self {
            backend,
            display,
            play: None,
            pending: None,
            attached: None,
            picture: None,
            dirty: false,
            generation: 0,
            paused: false,
            frozen: 0,
            due: 0,
            origin: 0,
            retry_at: 0,
            position: 0.,
            draw_effect: Effect::None,
            selection_revision: 0,
            trace: None,
            shown: 0,
            last_error: String::new(),
            frames: 0,
            late: 0,
        }
    }
    pub fn set(&mut self, path: &std::path::Path, settings: Settings) -> Result<(), String> {
        self.set_request(
            path,
            settings,
            false,
            self.selection_revision.wrapping_add(1),
        )
    }
    pub fn set_restoring(
        &mut self,
        path: &std::path::Path,
        settings: Settings,
    ) -> Result<(), String> {
        self.set_request(
            path,
            settings,
            true,
            self.selection_revision.wrapping_add(1),
        )
    }
    pub fn open_trace(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.trace = Some(trace::Trace::open(path)?);
        Ok(())
    }
    pub fn set_request(
        &mut self,
        path: &std::path::Path,
        settings: Settings,
        restoring: bool,
        id: u64,
    ) -> Result<(), String> {
        valid_fps(settings)?;
        let stream = self.backend.open(path, 0.)?;
        self.pending = Some(Pending {
            source: path.into(),
            stream,
            settings,
            restoring,
            id,
        });
        Ok(())
    }
    /// Apply a validated settings overlay to the already active primary source
    /// without opening another decoder or changing its origin or selection ID.
    pub fn adjust(
        &mut self,
        settings: Settings,
        wall: &mut dyn FnMut() -> Stamp,
    ) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("Wallpaper switch pending. Wait for it to finish and edit again.".into());
        }
        let Some(source) = self.play.as_mut() else {
            return Err("No active wallpaper on the selected output.".into());
        };
        valid_fps(settings)?;
        if source.settings != settings {
            let draw = adjustment_draw_settings(source.settings, settings, self.paused);
            let mut clock = || if self.paused { self.frozen } else { wall() };
            let stamp = if let Some((_, scene)) = &mut self.attached {
                let frame = self
                    .picture
                    .as_ref()
                    .ok_or("Missing active wallpaper frame")?;
                self.backend.adjust_at(scene, frame, draw, &mut clock)?
            } else {
                clock()
            };
            source.settings = settings;
            self.draw_effect = draw.effect;
            self.origin = stamp;
            self.due = stamp;
            self.dirty = true;
        }
        self.last_error.clear();
        Ok(())
    }
    pub fn current_settings(&self) -> Option<Settings> {
        self.play.as_ref().map(|p| p.settings)
    }
    pub fn stop(&mut self) {
        self.pending = None;
        self.play = None;
        self.attached = None;
        self.picture = None;
        self.dirty = false;
        self.position = 0.;
        self.retry_at = 0;
        self.last_error.clear();
        self.display.hide();
    }
    pub fn retry(&mut self) {
        self.retry_at = 0;
        self.display.retry();
    }
    /// Changes only when a candidate has become the committed source.
    pub fn selection_revision(&self) -> u64 {
        self.selection_revision
    }
    /// Cancel only a candidate source; the committed scene keeps playing.
    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }
    pub fn current_scene(&self) -> Option<&B::Scene> {
        self.attached.as_ref().map(|(_, scene)| scene)
    }
    pub fn settled_still(&self) -> bool {
        self.current_scene()
            .is_some_and(|scene| self.backend.stage(scene) >= 2.8)
            && self
                .play
                .as_ref()
                .and_then(|p| p.stream.as_ref())
                .is_some_and(|stream| self.backend.still(stream))
    }
    pub fn active(&self) -> bool {
        self.play.is_some()
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn position(&self) -> Option<f64> {
        self.picture
            .as_ref()
            .map(|f| self.backend.pts(f))
            .or_else(|| self.play.as_ref().map(|_| self.position))
    }
    fn now(&self, wall: Stamp) -> Stamp {
        if self.paused {
            self.frozen
        } else {
            wall
        }
    }
    fn pause(&mut self, on: bool, wall: Stamp) {
        if on == self.paused {
            return;
        }
        if on {
            self.frozen = wall;
        } else if let Some(p) = &mut self.play {
            let delta = wall - self.frozen;
            p.origin += delta;
            self.origin += delta;
            self.due += delta;
            self.shown += delta;
        }
        self.paused = on;
    }
    fn prepare(&mut self, size: Size, stamp: Stamp) -> Result<(), String> {
        let Some(p) = self.pending.as_mut() else {
            return Ok(());
        };
        let Some(f) = self.backend.frame(&mut p.stream, 0.)? else {
            return Ok(());
        };
        let mut settings = p.settings;
        if self.paused || p.restoring {
            settings.effect = Effect::None;
        }
        // Keep a replaced scene alive until new renderer initialization succeeds.
        if let Some((_, s)) = self.attached.as_mut().filter(|(old, _)| *old == size) {
            self.backend.handoff(s, &f, settings)?;
        } else {
            let scene = self.backend.scene(size, &f, settings)?;
            self.attached = Some((size, scene));
        }
        let p = self.pending.take().expect("pending prepared");
        self.selection_revision = self.selection_revision.wrapping_add(1);
        self.play = Some(Playback {
            source: p.source,
            stream: Some(p.stream),
            settings: p.settings,
            origin: stamp,
            id: p.id,
        });
        self.draw_effect = settings.effect;
        self.picture = Some(f);
        self.dirty = true;
        self.due = stamp;
        self.origin = stamp;
        self.position = 0.;
        self.last_error.clear();
        Ok(())
    }
    fn restore(&mut self, size: Size, stamp: Stamp) -> Result<bool, String> {
        let p = self.play.as_mut().expect("has media");
        if p.stream.is_none() {
            p.stream = Some(self.backend.open(&p.source, self.position)?);
        }
        let stream = p.stream.as_mut().expect("opened stream");
        let Some(f) = self.backend.frame(stream, self.position)? else {
            return Ok(false);
        };
        let mut direct = p.settings;
        direct.effect = Effect::None;
        let scene = self.backend.scene(size, &f, direct)?;
        self.attached = Some((size, scene));
        self.picture = Some(f);
        self.draw_effect = Effect::None;
        self.dirty = true;
        self.due = stamp;
        self.origin = stamp;
        p.origin = after(stamp, -self.position);
        self.last_error.clear();
        Ok(true)
    }
    fn resize(&mut self, size: Size, stamp: Stamp) -> Result<bool, String> {
        let p = self.play.as_mut().expect("has media");
        let stream = p.stream.as_mut().expect("attached stream");
        let Some(f) = self
            .backend
            .frame(stream, seconds(p.origin, stamp).max(0.))?
        else {
            return Ok(false);
        };
        let mut direct = p.settings;
        direct.effect = Effect::None;
        let scene = self.backend.scene(size, &f, direct)?;
        self.attached = Some((size, scene));
        self.picture = Some(f);
        self.dirty = true;
        self.due = stamp;
        self.origin = stamp;
        self.draw_effect = Effect::None;
        Ok(true)
    }
    /// The callback reads a monotonic clock (nanoseconds in one common epoch).
    /// Rendering uses the tick-start timestamp; the returned remaining delay is
    /// recalculated after draw and presentation with the same clock.
    pub fn tick(
        &mut self,
        mut clock: impl FnMut() -> Stamp,
        decision: &Decision,
    ) -> Result<i32, String> {
        let wall = clock();
        self.pause(decision.paused, wall);
        let stamp = self.now(wall);
        let output = self.display.output();
        if output.generation != self.generation {
            self.generation = output.generation;
            self.dirty = true;
        }
        if output.size.0 <= 0 || output.size.1 <= 0 {
            return Ok(if self.pending() { 4 } else { 1000 });
        }
        // Original tick reconciles display geometry before committing a replacement.
        if self
            .attached
            .as_ref()
            .is_some_and(|(size, _)| *size != output.size)
            && !self.resize(output.size, stamp)?
        {
            return Ok(4);
        }
        if let Err(error) = self.prepare(output.size, stamp) {
            self.last_error = error;
            self.pending = None;
        }
        let delay = if self.pending() { 4 } else { 1000 };
        if !self.active() {
            return Ok(delay);
        }
        if decision.unload {
            if self.attached.take().is_some() {
                self.position = self
                    .picture
                    .take()
                    .as_ref()
                    .map(|f| self.backend.pts(f))
                    .unwrap_or(0.);
                self.display.hide();
            }
            self.play.as_mut().unwrap().stream = None;
            return Ok(delay);
        }
        if self.attached.is_none() {
            if wall < self.retry_at {
                return Ok(delay);
            }
            match self.restore(output.size, stamp) {
                Ok(true) => {}
                Ok(false) => return Ok(4),
                Err(error) => {
                    self.last_error = error;
                    self.play.as_mut().unwrap().stream = None;
                    self.retry_at = after(wall, 5.);
                    return Ok(delay);
                }
            }
        }
        if !output.ready {
            return Ok(delay);
        }
        let p = self.play.as_mut().unwrap();
        let s = &mut self.attached.as_mut().unwrap().1;
        let stream = p.stream.as_mut().unwrap();
        let done = self.backend.stage(s) >= 2.8;
        let still = self.backend.still(stream);
        if !self.dirty && (self.paused || (done && still)) {
            self.display.idle();
            return Ok(delay);
        }
        if self.due <= stamp || self.dirty {
            let plan = frame_plan(FrameInput {
                dirty: self.dirty,
                done,
                effect: self.draw_effect,
                clock: stamp,
                play_origin: p.origin,
                transition_origin: self.origin,
                due: self.due,
                settings_fps: p.settings.fps,
                policy_fps: decision.fps_cap,
                stream_fps: self.backend.fps(stream),
            });
            let f = if self.paused && self.picture.is_some() {
                self.picture.clone()
            } else {
                match self.backend.frame(stream, plan.elapsed) {
                    Ok(f) => f,
                    Err(e) => {
                        self.last_error = e;
                        return Ok(delay);
                    }
                }
            };
            if let Some(f) = f {
                let update = self.dirty
                    || !done
                    || self
                        .picture
                        .as_ref()
                        .is_none_or(|old| !self.backend.same(old, &f));
                if update {
                    let dispatch = self.trace.as_ref().map(|_| clock());
                    self.display.begin();
                    self.backend.draw(s, &f, plan.animation)?;
                    self.display.submit(s, output.size)?;
                    let submit_ms = dispatch.map(|start| 1000. * seconds(start, clock()));
                    let swap_ms = self.display.present();
                    if let (Some(trace), Some(submit_ms)) = (&mut self.trace, submit_ms) {
                        trace.frame(trace::Frame {
                            id: p.id,
                            elapsed: plan.elapsed,
                            phase: self.backend.phase(s),
                            pts: self.backend.pts(&f),
                            interval_ms: if self.dirty {
                                0.
                            } else {
                                1000. * seconds(self.shown, stamp)
                            },
                            submit_ms,
                            swap_ms,
                            missed: plan.skipped,
                        });
                    }
                    self.shown = stamp;
                    self.frames += 1;
                    self.picture = Some(f);
                }
                self.late += plan.skipped as u64;
                self.due = plan.due;
                self.dirty = false;
            } else {
                return Ok(4);
            }
        }
        if self.paused || (self.backend.stage(s) >= 2.8 && still) {
            self.display.idle();
            Ok(delay)
        } else {
            Ok(next_delay(self.now(clock()), self.due, delay))
        }
    }
}
