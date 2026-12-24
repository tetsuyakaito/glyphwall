//! Transport-independent port of the pinned Glyphfall Wayland monitor state.
//! All OS calls are deferred to an adapter; this crate opens no socket.
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}
impl Size {
    pub fn new(w: i32, h: i32) -> Self {
        Self { w, h }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Global {
    Compositor,
    LayerShell,
    Viewporter,
    Output,
}
impl Global {
    pub fn interface(self) -> &'static str {
        match self {
            Self::Compositor => "wl_compositor",
            Self::LayerShell => "zwlr_layer_shell_v1",
            Self::Viewporter => "wp_viewporter",
            Self::Output => "wl_output",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: u32,
    pub name: String,
    pub size: Size,
    pub ready: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    BindGlobal(Global, u32, u32),
    OutputListener(u32),
    Surface(u32),
    LayerBackground(u32),
    LayerListener(u32),
    LayerSize(u32, Size),
    LayerAnchor(u32, u32),
    ExclusiveZone(u32, i32),
    Keyboard(u32, u32),
    InputRegionEmpty(u32),
    Viewport(u32),
    Commit(u32),
    Ack(u32, u32),
    Destination(u32, Size),
    BufferScale(u32, i32),
    ResizeWindow(u32, Size),
    CreateWindow(u32, Size),
    CreateEglSurface(u32),
    BindEgl(Option<u32>),
    RequestFrame(u32),
    FrameListener(u32),
    Swap(u32),
    ReleaseEgl(u32),
    DestroyWindow(u32),
    DestroyCallback(u32),
    DestroyViewport(u32),
    DestroyLayer(u32),
    DestroySurface(u32),
    ReleaseOutput(u32),
    DestroyOutput(u32),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Global(Global, u32, u32),
    Geometry(u32, i32),
    Mode(u32, bool, Size),
    Announced(u32),
    Scale(u32, i32),
    Name(u32, String),
    Configure(u32, u32, Size),
    Close(u32),
    Frame(u32),
}
#[derive(Debug)]
struct Monitor {
    name: String,
    output_version: u32,
    surface_version: Option<u32>,
    viewport: bool,
    has_window: bool,
    has_target: bool,
    pending: bool,
    mode: Size,
    logical: Size,
    size: Size,
    scale: i32,
    transform: i32,
    dirty: bool,
    configured: bool,
    closed: bool,
    announced: bool,
}
impl Monitor {
    fn new(id: u32, server_version: u32) -> Self {
        Self {
            name: format!("WL-{id}"),
            output_version: server_version.min(4),
            surface_version: None,
            viewport: false,
            has_window: false,
            has_target: false,
            pending: false,
            mode: Size::default(),
            logical: Size::default(),
            size: Size::default(),
            scale: 1,
            transform: 0,
            dirty: true,
            configured: false,
            closed: false,
            announced: server_version < 2,
        }
    }
    fn configure(&mut self, id: u32, version: u32, views: bool, a: &mut Vec<Action>) {
        self.surface_version = Some(version);
        a.extend([
            Action::Surface(id),
            Action::LayerBackground(id),
            Action::LayerListener(id),
            Action::LayerSize(id, Size::new(0, 0)),
            Action::LayerAnchor(id, 15),
            Action::ExclusiveZone(id, -1),
            Action::Keyboard(id, 0),
            Action::InputRegionEmpty(id),
        ]);
        if views {
            self.viewport = true;
            a.push(Action::Viewport(id));
        }
        a.push(Action::Commit(id));
    }
    fn resize(&mut self, id: u32, a: &mut Vec<Action>) -> Result<(), String> {
        let mut pixels = self.mode;
        if self.transform & 1 != 0 {
            std::mem::swap(&mut pixels.w, &mut pixels.h);
        }
        let dest = Size::new(
            if self.logical.w != 0 {
                self.logical.w
            } else {
                (pixels.w / self.scale).max(1)
            },
            if self.logical.h != 0 {
                self.logical.h
            } else {
                (pixels.h / self.scale).max(1)
            },
        );
        if self.viewport && pixels.w > 0 && pixels.h > 0 {
            a.push(Action::Destination(id, dest));
        } else {
            let supports_scale = self.surface_version.expect("configured surface") >= 3;
            let factor = if supports_scale { self.scale } else { 1 };
            if supports_scale {
                a.push(Action::BufferScale(id, factor));
            }
            let dimension = |n: i32| n.checked_mul(factor).ok_or("Wayland output size overflows");
            pixels = Size::new(dimension(dest.w)?, dimension(dest.h)?);
        }
        if self.has_window && self.size != pixels {
            a.push(Action::ResizeWindow(id, pixels));
            if self.pending {
                a.push(Action::DestroyCallback(id));
                self.pending = false;
            }
        } else if self.has_window {
            a.push(Action::Commit(id));
        }
        self.size = pixels;
        self.dirty = false;
        Ok(())
    }
    fn destroy(self, id: u32, a: &mut Vec<Action>) {
        if self.has_target {
            a.push(Action::ReleaseEgl(id));
        }
        if self.has_window {
            a.push(Action::DestroyWindow(id));
        }
        if self.pending {
            a.push(Action::DestroyCallback(id));
        }
        if self.viewport {
            a.push(Action::DestroyViewport(id));
        }
        if self.surface_version.is_some() {
            a.push(Action::DestroyLayer(id));
            a.push(Action::DestroySurface(id));
        }
        a.push(if self.output_version >= 3 {
            Action::ReleaseOutput(id)
        } else {
            Action::DestroyOutput(id)
        });
    }
}
/// Pure output registry, intended to be used by a native protocol adapter on the event thread.
#[derive(Default)]
pub struct State {
    compositor: Option<u32>,
    layer_shell: Option<u32>,
    views: bool,
    monitors: BTreeMap<u32, Monitor>,
}
impl State {
    pub fn globals_ready(&self) -> Result<(), String> {
        if self.compositor.is_none() || self.layer_shell.is_none() {
            return Err("Missing wl_compositor or zwlr_layer_shell_v1. Check wayland-info and use a compositor with layer-shell support".into());
        }
        Ok(())
    }
    pub fn event(&mut self, event: Event, out: &mut Vec<Action>) {
        let id = match event {
            Event::Global(n, id, v) => {
                let bound = v.min(if n == Global::Viewporter { 1 } else { 4 });
                match n {
                    Global::Compositor => self.compositor = Some(bound),
                    Global::LayerShell => self.layer_shell = Some(bound),
                    Global::Viewporter => self.views = true,
                    Global::Output => {
                        self.monitors.insert(id, Monitor::new(id, v));
                    }
                }
                out.push(Action::BindGlobal(n, id, bound));
                if n == Global::Output {
                    out.push(Action::OutputListener(id));
                }
                return;
            }
            Event::Geometry(id, _)
            | Event::Mode(id, _, _)
            | Event::Announced(id)
            | Event::Scale(id, _)
            | Event::Name(id, _)
            | Event::Configure(id, _, _)
            | Event::Close(id)
            | Event::Frame(id) => id,
        };
        let Some(m) = self.monitors.get_mut(&id) else {
            return;
        };
        match event {
            Event::Geometry(_, v) => {
                m.transform = v;
                m.dirty = true;
            }
            Event::Mode(_, current, size) => {
                if current {
                    m.mode = size;
                    m.dirty = true;
                }
            }
            Event::Announced(_) => m.announced = true,
            Event::Scale(_, value) => {
                m.scale = value.max(1);
                m.dirty = true;
            }
            Event::Name(_, name) => m.name = name,
            Event::Configure(_, serial, logical) => {
                out.push(Action::Ack(id, serial));
                m.logical = logical;
                m.configured = true;
                m.dirty = true;
            }
            Event::Close(_) => m.closed = true,
            Event::Frame(_) => {
                if m.pending {
                    out.push(Action::DestroyCallback(id));
                    m.pending = false;
                }
            }
            Event::Global(..) => unreachable!(),
        }
    }
    pub fn update(&mut self, out: &mut Vec<Action>) -> Result<(), String> {
        self.globals_ready()?;
        let closed: Vec<_> = self
            .monitors
            .iter()
            .filter_map(|(&id, m)| m.closed.then_some(id))
            .collect();
        for id in closed {
            self.monitors.remove(&id).unwrap().destroy(id, out);
        }
        for (&id, m) in &mut self.monitors {
            if m.surface_version.is_none() {
                m.configure(
                    id,
                    self.compositor.expect("bound compositor"),
                    self.views,
                    out,
                );
            }
            if m.configured && m.dirty {
                m.resize(id, out)?;
            }
        }
        Ok(())
    }
    pub fn outputs(&self) -> impl Iterator<Item = Output> + '_ {
        self.monitors
            .iter()
            .filter(|(_, m)| m.announced && m.configured)
            .map(|(&id, m)| Output {
                id,
                name: m.name.clone(),
                size: m.size,
                ready: !m.pending,
            })
    }
    pub fn output_id(&self, name: &str) -> Result<u32, String> {
        self.monitors
            .iter()
            .find(|(_, m)| m.name == name)
            .map(|(&id, _)| id)
            .ok_or_else(|| format!("Unknown Wayland output {name}"))
    }
    /// Queue the successful sequence as data for a mock or infallible driver.
    pub fn begin(&mut self, id: u32, out: &mut Vec<Action>) -> Result<(), String> {
        self.begin_with(id, |a| {
            out.push(a);
            Ok(())
        })
    }
    /// Perform native acquisition in order. If native window creation fails it
    /// is retried on the next begin. If EGL surface creation fails after that,
    /// keep the native window but park on no surface the next time, as in C++.
    pub fn begin_with(
        &mut self,
        id: u32,
        mut call: impl FnMut(Action) -> Result<(), String>,
    ) -> Result<(), String> {
        let m = self
            .monitors
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown Wayland output id {id}"))?;
        if !m.configured || m.closed || m.surface_version.is_none() {
            return Err("Wayland output not configured".into());
        }
        if !m.has_window {
            call(Action::CreateWindow(id, m.size))?;
            m.has_window = true;
            call(Action::CreateEglSurface(id))?;
            m.has_target = true;
        }
        call(Action::BindEgl(m.has_target.then_some(id)))
    }
    /// Queue a successful request-frame/swap sequence.
    pub fn present(&mut self, id: u32, out: &mut Vec<Action>) -> Result<(), String> {
        self.present_with(id, |a| {
            out.push(a);
            Ok(())
        })
    }
    /// Keep the frame callback pending even when native swap fails; teardown or a
    /// successful compositor callback owns cancellation, just as in C++.
    pub fn present_with(
        &mut self,
        id: u32,
        mut call: impl FnMut(Action) -> Result<(), String>,
    ) -> Result<(), String> {
        let m = self
            .monitors
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown Wayland output id {id}"))?;
        if !m.has_target || m.closed || m.pending {
            return Err("Wayland output not ready for presentation".into());
        }
        call(Action::RequestFrame(id))?;
        m.pending = true;
        call(Action::FrameListener(id))?;
        call(Action::Swap(id))
    }
    pub fn drain(&mut self, out: &mut Vec<Action>) {
        for (id, m) in std::mem::take(&mut self.monitors) {
            m.destroy(id, out);
        }
    }
    /// Mirror prepare/flush/poll/read sequencing. Backend returns any pending events
    /// in dispatch order. Events are applied before the next geometry update.
    pub fn dispatch(
        &mut self,
        io: &mut impl DispatchIo,
        fd: i32,
        ms: i32,
        out: &mut Vec<Action>,
    ) -> Result<(), String> {
        if !io.prepare_read() {
            return self.pending(io, out);
        }
        let event = match (|| {
            let writable = io.flush()? == Flush::WouldBlock;
            io.wait(fd, ms, writable)
        })() {
            Ok(e) => e,
            Err(e) => {
                io.cancel_read();
                return Err(e);
            }
        };
        if event & (POLLIN | POLLERR | POLLHUP) != 0 {
            io.read_events()?;
            self.pending(io, out)
        } else {
            io.cancel_read();
            Ok(())
        }
    }
    fn pending(&mut self, io: &mut impl DispatchIo, out: &mut Vec<Action>) -> Result<(), String> {
        for event in io.pending()? {
            self.event(event, out);
        }
        self.update(out)
    }
}
pub const POLLIN: i16 = 1;
pub const POLLOUT: i16 = 4;
pub const POLLERR: i16 = 8;
pub const POLLHUP: i16 = 16;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flush {
    Sent,
    WouldBlock,
}
pub trait DispatchIo {
    fn prepare_read(&mut self) -> bool;
    fn flush(&mut self) -> Result<Flush, String>;
    fn wait(&mut self, control_fd: i32, timeout_ms: i32, writable: bool) -> Result<i16, String>;
    fn cancel_read(&mut self);
    fn read_events(&mut self) -> Result<(), String>;
    fn pending(&mut self) -> Result<Vec<Event>, String>;
}
