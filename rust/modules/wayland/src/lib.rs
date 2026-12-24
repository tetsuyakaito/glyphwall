// SPDX-License-Identifier: GPL-3.0-or-later
//! Rust native Wayland/layer-shell wallpaper host, based on platform/wayland.cpp.
//! Keep GL users on this thread and drop them before the host.
mod api;
mod egl;
use api::*;
use glyphfall_wayland_state::{Action, DispatchIo, Event, Flush, Global, State};
pub use glyphfall_wayland_state::{Output, Size};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{c_char, CStr},
    io,
    marker::PhantomData,
    mem,
    os::fd::RawFd,
    ptr::{null, null_mut},
    rc::Rc,
};
const DISCONNECT: &str = "Wayland compositor disconnected or protocol error";
const EGL_MAX_RETRY: &str = "Cannot create Wayland EGL window";
const EAGAIN: i32 = 11;
const EINTR: i32 = 4;
struct Tag {
    wire: *const RefCell<Wire>,
    id: u32,
}
#[derive(Default)]
struct Handles {
    _tag: Option<Box<Tag>>,
    output: P,
    surface: P,
    layer: P,
    viewport: P,
    callback: P,
    window: P,
    target: P,
}
#[derive(Default)]
struct Wire {
    registry: P,
    compositor: P,
    shell: P,
    views: P,
    outputs: BTreeMap<u32, Handles>,
    queue: Vec<Event>,
    error: Option<String>,
}
#[repr(C)]
struct RegistryListener {
    global: unsafe extern "C" fn(P, P, u32, *const c_char, u32),
    remove: unsafe extern "C" fn(P, P, u32),
}
#[repr(C)]
struct OutputListener {
    geometry:
        unsafe extern "C" fn(P, P, i32, i32, i32, i32, i32, *const c_char, *const c_char, i32),
    mode: unsafe extern "C" fn(P, P, u32, i32, i32, i32),
    done: unsafe extern "C" fn(P, P),
    scale: unsafe extern "C" fn(P, P, i32),
    name: unsafe extern "C" fn(P, P, *const c_char),
    description: unsafe extern "C" fn(P, P, *const c_char),
}
#[repr(C)]
struct LayerListener {
    configure: unsafe extern "C" fn(P, P, u32, u32, u32),
    closed: unsafe extern "C" fn(P, P),
}
#[repr(C)]
struct CallbackListener {
    done: unsafe extern "C" fn(P, P, u32),
}
unsafe fn emit(data: P, e: impl FnOnce(u32) -> Event) {
    let tag = &*data.cast::<Tag>();
    if let Ok(mut wire) = (*tag.wire).try_borrow_mut() {
        wire.queue.push(e(tag.id));
    }
}
unsafe extern "C" fn global(data: P, registry: P, id: u32, name: *const c_char, v: u32) {
    let cell = data.cast::<RefCell<Wire>>();
    let Ok(mut w) = (*cell).try_borrow_mut() else {
        return;
    };
    let g = match CStr::from_ptr(name).to_bytes() {
        b"wl_compositor" => Global::Compositor,
        b"zwlr_layer_shell_v1" => Global::LayerShell,
        b"wp_viewporter" => Global::Viewporter,
        b"wl_output" => Global::Output,
        _ => return,
    };
    let r = (|| -> Result<(), String> {
        let n = v.min(if g == Global::Viewporter { 1 } else { 4 });
        let iface = match g {
            Global::Compositor => &wl_compositor_interface,
            Global::LayerShell => &zwlr_layer_shell_v1_interface,
            Global::Viewporter => &wp_viewporter_interface,
            Global::Output => &wl_output_interface,
        };
        let p = api::bind(registry, id, iface, n)?;
        match g {
            Global::Compositor => w.compositor = p,
            Global::LayerShell => w.shell = p,
            Global::Viewporter => w.views = p,
            Global::Output => {
                let tag = Box::new(Tag { wire: cell, id });
                if let Err(e) = listener(p, &OUTPUT, (&*tag as *const Tag).cast_mut().cast()) {
                    discard(p);
                    return Err(e);
                }
                w.outputs.insert(
                    id,
                    Handles {
                        output: p,
                        _tag: Some(tag),
                        ..Handles::default()
                    },
                );
            }
        }
        w.queue.push(Event::Global(g, id, v));
        Ok(())
    })();
    if let Err(e) = r {
        w.error.get_or_insert(e);
    }
}
unsafe extern "C" fn removed(data: P, _: P, id: u32) {
    if let Ok(mut w) = (*data.cast::<RefCell<Wire>>()).try_borrow_mut() {
        if w.outputs.contains_key(&id) {
            w.queue.push(Event::Close(id));
        }
    }
}
unsafe extern "C" fn geometry(
    d: P,
    _: P,
    _: i32,
    _: i32,
    _: i32,
    _: i32,
    _: i32,
    _: *const c_char,
    _: *const c_char,
    t: i32,
) {
    emit(d, |id| Event::Geometry(id, t));
}
unsafe extern "C" fn mode(d: P, _: P, f: u32, w: i32, h: i32, _: i32) {
    emit(d, |id| Event::Mode(id, f & 1 != 0, Size::new(w, h)));
}
unsafe extern "C" fn announced(d: P, _: P) {
    emit(d, Event::Announced);
}
unsafe extern "C" fn scale(d: P, _: P, s: i32) {
    emit(d, |id| Event::Scale(id, s));
}
unsafe extern "C" fn name(d: P, _: P, n: *const c_char) {
    let n = CStr::from_ptr(n).to_string_lossy().into_owned();
    emit(d, |id| Event::Name(id, n));
}
unsafe extern "C" fn description(_: P, _: P, _: *const c_char) {}
unsafe extern "C" fn configure(d: P, layer: P, serial: u32, w: u32, h: u32) {
    // Same synchronous acknowledgement as the C++ listener, before dispatch returns.
    request(layer, 6, [A { u: serial }]);
    emit(d, |id| {
        Event::Configure(id, serial, Size::new(w as i32, h as i32))
    });
}
unsafe extern "C" fn closed(d: P, _: P) {
    emit(d, Event::Close);
}
unsafe extern "C" fn frame_done(d: P, cb: P, _: u32) {
    let tag = &*d.cast::<Tag>();
    // Clear native handle immediately; interpreting DestroyCallback after this
    // queued event will find null and therefore not free it a second time.
    if let Ok(mut w) = (*tag.wire).try_borrow_mut() {
        if let Some(m) = w.outputs.get_mut(&tag.id) {
            if m.callback == cb {
                discard(cb);
                m.callback = null_mut();
                w.queue.push(Event::Frame(tag.id));
            }
        }
    }
}
static REGISTRY: RegistryListener = RegistryListener {
    global,
    remove: removed,
};
static OUTPUT: OutputListener = OutputListener {
    geometry,
    mode,
    done: announced,
    scale,
    name,
    description,
};
static LAYER: LayerListener = LayerListener { configure, closed };
static CALLBACK: CallbackListener = CallbackListener { done: frame_done };
impl Wire {
    fn take_events(&mut self) -> Result<Vec<Event>, String> {
        if let Some(e) = self.error.take() {
            Err(e)
        } else {
            Ok(mem::take(&mut self.queue))
        }
    }
    fn mon(&mut self, id: u32) -> Result<&mut Handles, String> {
        self.outputs
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown Wayland output id {id}"))
    }
    unsafe fn cleanup_display(&mut self) {
        destructor(self.views, 0);
        if !self.shell.is_null() {
            if wl_proxy_get_version(self.shell) >= 3 {
                destructor(self.shell, 1);
            } else {
                discard(self.shell);
            }
        }
        discard(self.compositor);
        discard(self.registry);
    }
}
fn display_result(v: i32) -> Result<(), String> {
    if v < 0 {
        Err(DISCONNECT.into())
    } else {
        Ok(())
    }
}
/// Native layer-shell output host. The Wayland display and its one EGL context
/// are owned here and must outlive all renderer resources. Neither Send nor Sync.
pub struct Wayland {
    display: P,
    wire: Box<RefCell<Wire>>,
    state: State,
    egl: egl::Egl,
    _thread: PhantomData<Rc<()>>,
}
impl Wayland {
    pub fn connect() -> Result<Self, String> {
        unsafe {
            let d = wl_display_connect(null());
            if d.is_null() {
                return Err(
                    "Cannot connect to Wayland. Check WAYLAND_DISPLAY and XDG_RUNTIME_DIR".into(),
                );
            }
            let mut w = Self {
                display: d,
                wire: Box::new(RefCell::new(Wire::default())),
                state: State::default(),
                egl: egl::Egl::default(),
                _thread: PhantomData,
            };
            let registry = api::new(d, 1, &wl_registry_interface, [A::empty()])?;
            w.wire.borrow_mut().registry = registry;
            listener(
                registry,
                &REGISTRY,
                (&*w.wire as *const RefCell<Wire>).cast_mut().cast(),
            )?;
            w.roundtrip()?;
            w.roundtrip()?;
            // A current surfaceless context backed by this Wayland display.
            w.egl.initialize(w.display)?;
            Ok(w)
        }
    }
    fn roundtrip(&mut self) -> Result<(), String> {
        display_result(unsafe { wl_display_roundtrip(self.display) })?;
        let events = self.wire.borrow_mut().take_events()?;
        let mut actions = Vec::new();
        for e in events {
            self.state.event(e, &mut actions);
        }
        self.state.update(&mut actions)?;
        self.actions(actions)
    }
    fn actions(&mut self, actions: Vec<Action>) -> Result<(), String> {
        for a in actions {
            unsafe {
                apply(&self.wire, &mut self.egl, a)?;
            }
        }
        Ok(())
    }
    pub fn outputs(&self) -> impl Iterator<Item = Output> + '_ {
        self.state.outputs()
    }
    pub fn begin(&mut self, name: &str) -> Result<(), String> {
        let id = self.state.output_id(name)?;
        let wire = &self.wire;
        let egl = &mut self.egl;
        self.state
            .begin_with(id, |a| unsafe { apply(wire, egl, a) })
    }
    pub fn present(&mut self, name: &str) -> Result<(), String> {
        let id = self.state.output_id(name)?;
        let wire = &self.wire;
        let egl = &mut self.egl;
        self.state
            .present_with(id, |a| unsafe { apply(wire, egl, a) })
    }
    pub fn dispatch(&mut self, fd: RawFd, timeout_ms: i32) -> Result<(), String> {
        let mut actions = Vec::new();
        let mut io = NativeIo {
            display: self.display,
            wire: &self.wire,
        };
        let r = self.state.dispatch(&mut io, fd, timeout_ms, &mut actions);
        // Pending may already have acknowledged configure or destroyed callbacks.
        // Process any action prefix before reporting an error in later work.
        self.actions(actions)?;
        r
    }
}
impl Drop for Wayland {
    fn drop(&mut self) {
        let mut actions = Vec::new();
        self.state.drain(&mut actions);
        let _ = self.actions(actions);
        // A failed roundtrip may have created native proxies before model events
        // have been applied. Clean any such remainder exactly once.
        let leftovers = mem::take(&mut self.wire.borrow_mut().outputs);
        for (_, m) in leftovers {
            unsafe {
                self.egl.release(m.target);
                if !m.window.is_null() {
                    wl_egl_window_destroy(m.window);
                }
                discard(m.callback);
                destructor(m.viewport, 0);
                destructor(m.layer, 7);
                destructor(m.surface, 0);
                if !m.output.is_null() && wl_proxy_get_version(m.output) >= 3 {
                    destructor(m.output, 0);
                } else {
                    discard(m.output);
                }
            }
        }
        unsafe {
            self.egl.terminate();
            self.wire.borrow_mut().cleanup_display();
            wl_display_flush(self.display);
            wl_display_disconnect(self.display);
        }
    }
}
unsafe fn apply(cell: &RefCell<Wire>, egl: &mut egl::Egl, a: Action) -> Result<(), String> {
    use Action::*;
    match a {
        // These callbacks are handled inline, as the upstream generated wrappers do.
        BindGlobal(..) | OutputListener(..) | Ack(..) => (),
        BindEgl(id) => {
            let s = if let Some(id) = id {
                cell.borrow_mut().mon(id)?.target
            } else {
                null_mut()
            };
            egl.bind(s)?;
        }
        CreateEglSurface(id) => {
            let win = cell.borrow_mut().mon(id)?.window;
            let target = egl.create(win)?;
            cell.borrow_mut().mon(id)?.target = target;
        }
        Swap(id) => {
            let s = cell.borrow_mut().mon(id)?.target;
            egl.swap(s)?;
        }
        ReleaseEgl(id) => {
            let s = mem::take(&mut cell.borrow_mut().mon(id)?.target);
            egl.release(s);
        }
        a => {
            let mut w = cell.borrow_mut();
            match a {
                Surface(id) => {
                    let s = api::new(w.compositor, 0, &wl_surface_interface, [A::empty()])?;
                    w.mon(id)?.surface = s;
                }
                LayerBackground(id) => {
                    let shell = w.shell;
                    let m = w.mon(id)?;
                    m.layer = api::new(
                        shell,
                        0,
                        &zwlr_layer_surface_v1_interface,
                        [
                            A::empty(),
                            A { o: m.surface },
                            A { o: m.output },
                            A { u: 0 },
                            A {
                                s: c"glyphfall".as_ptr(),
                            },
                        ],
                    )?;
                }
                LayerListener(id) => {
                    let m = w.mon(id)?;
                    let data = (&**m._tag.as_ref().expect("output tag") as *const Tag)
                        .cast_mut()
                        .cast();
                    listener(m.layer, &LAYER, data)?;
                }
                LayerSize(id, s) => request(
                    w.mon(id)?.layer,
                    0,
                    [A { u: s.w as u32 }, A { u: s.h as u32 }],
                ),
                LayerAnchor(id, f) => request(w.mon(id)?.layer, 1, [A { u: f }]),
                ExclusiveZone(id, n) => request(w.mon(id)?.layer, 2, [A { i: n }]),
                Keyboard(id, k) => request(w.mon(id)?.layer, 4, [A { u: k }]),
                InputRegionEmpty(id) => {
                    let surface = w.mon(id)?.surface;
                    let region = api::new(w.compositor, 1, &wl_region_interface, [A::empty()])?;
                    request(surface, 5, [A { o: region }]);
                    destructor(region, 0);
                }
                Viewport(id) => {
                    let view = w.views;
                    let m = w.mon(id)?;
                    m.viewport = api::new(
                        view,
                        1,
                        &wp_viewport_interface,
                        [A::empty(), A { o: m.surface }],
                    )?;
                }
                Commit(id) => request(w.mon(id)?.surface, 6, []),
                Destination(id, s) => request(w.mon(id)?.viewport, 2, [A { i: s.w }, A { i: s.h }]),
                BufferScale(id, s) => request(w.mon(id)?.surface, 8, [A { i: s }]),
                ResizeWindow(id, s) => wl_egl_window_resize(w.mon(id)?.window, s.w, s.h, 0, 0),
                CreateWindow(id, s) => {
                    let m = w.mon(id)?;
                    m.window = wl_egl_window_create(m.surface, s.w, s.h);
                    if m.window.is_null() {
                        return Err(EGL_MAX_RETRY.into());
                    }
                }
                RequestFrame(id) => {
                    let m = w.mon(id)?;
                    m.callback = api::new(m.surface, 3, &wl_callback_interface, [A::empty()])?;
                }
                FrameListener(id) => {
                    let m = w.mon(id)?;
                    let data = (&**m._tag.as_ref().expect("output tag") as *const Tag)
                        .cast_mut()
                        .cast();
                    listener(m.callback, &CALLBACK, data)?;
                }
                DestroyWindow(id) => {
                    let win = mem::take(&mut w.mon(id)?.window);
                    if !win.is_null() {
                        wl_egl_window_destroy(win);
                    }
                }
                DestroyCallback(id) => discard(mem::take(&mut w.mon(id)?.callback)),
                DestroyViewport(id) => destructor(mem::take(&mut w.mon(id)?.viewport), 0),
                DestroyLayer(id) => destructor(mem::take(&mut w.mon(id)?.layer), 7),
                DestroySurface(id) => destructor(mem::take(&mut w.mon(id)?.surface), 0),
                ReleaseOutput(id) | DestroyOutput(id) => {
                    if let Some(m) = w.outputs.remove(&id) {
                        if matches!(a, ReleaseOutput(_)) {
                            destructor(m.output, 0);
                        } else {
                            discard(m.output);
                        }
                    }
                }
                _ => unreachable!("EGL and inline actions are handled separately"),
            }
        }
    }
    Ok(())
}
struct NativeIo<'a> {
    display: P,
    wire: &'a RefCell<Wire>,
}
impl DispatchIo for NativeIo<'_> {
    fn prepare_read(&mut self) -> bool {
        unsafe { wl_display_prepare_read(self.display) >= 0 }
    }
    fn pending(&mut self) -> Result<Vec<Event>, String> {
        display_result(unsafe { wl_display_dispatch_pending(self.display) })?;
        self.wire.borrow_mut().take_events()
    }
    fn flush(&mut self) -> Result<Flush, String> {
        if unsafe { wl_display_flush(self.display) } >= 0 {
            Ok(Flush::Sent)
        } else if io::Error::last_os_error().raw_os_error() == Some(EAGAIN) {
            Ok(Flush::WouldBlock)
        } else {
            Err(DISCONNECT.into())
        }
    }
    fn wait(&mut self, ctl: i32, ms: i32, writable: bool) -> Result<i16, String> {
        use glyphfall_wayland_state::{POLLIN, POLLOUT};
        let mut fds = [
            Poll {
                fd: unsafe { wl_display_get_fd(self.display) },
                events: POLLIN | if writable { POLLOUT } else { 0 },
                revents: 0,
            },
            Poll {
                fd: ctl,
                events: POLLIN,
                revents: 0,
            },
        ];
        if unsafe { poll(fds.as_mut_ptr(), 2, ms) } < 0 {
            let errno = io::Error::last_os_error().raw_os_error().unwrap_or(0);
            if errno != EINTR {
                return Err(format!(
                    "poll desktop: {}",
                    unsafe { CStr::from_ptr(strerror(errno)) }.to_string_lossy()
                ));
            }
        }
        Ok(fds[0].revents)
    }
    fn read_events(&mut self) -> Result<(), String> {
        display_result(unsafe { wl_display_read_events(self.display) })
    }
    fn cancel_read(&mut self) {
        unsafe {
            wl_display_cancel_read(self.display);
        }
    }
}
