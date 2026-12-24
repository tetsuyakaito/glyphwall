// SPDX-License-Identifier: GPL-3.0-or-later
//! Production tick/GL blit using an actual EGL pbuffer and a mock output/control host.
use glyphfall_linux_daemon_control::{run_loop, serve_one, Control, Event, Quit, ReplyPeer};
use glyphfall_linux_headless_engine::Mode;
use glyphfall_linux_x11_daemon::{Host, Output, Runtime};
use glyphfall_offscreen::gl::Offscreen;
use glyphwall_settings::{Options, Settings};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    ffi::{c_char, c_void},
    path::PathBuf,
    ptr::{null, null_mut},
    rc::Rc,
};
type Handle = *mut c_void;
#[link(name = "EGL")]
extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> Option<unsafe extern "C" fn()>;
    fn eglInitialize(d: Handle, major: *mut i32, minor: *mut i32) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglChooseConfig(
        d: Handle,
        attr: *const i32,
        out: *mut Handle,
        size: i32,
        n: *mut i32,
    ) -> u32;
    fn eglCreateContext(d: Handle, config: Handle, share: Handle, attr: *const i32) -> Handle;
    fn eglCreatePbufferSurface(d: Handle, config: Handle, attr: *const i32) -> Handle;
    fn eglMakeCurrent(d: Handle, ds: Handle, rs: Handle, c: Handle) -> u32;
    fn eglSwapBuffers(d: Handle, s: Handle) -> u32;
    fn eglDestroyContext(d: Handle, c: Handle) -> u32;
    fn eglDestroySurface(d: Handle, s: Handle) -> u32;
    fn eglTerminate(d: Handle) -> u32;
}
#[link(name = "GL")]
extern "C" {
    fn glBindFramebuffer(target: u32, id: u32);
    fn glReadBuffer(mode: u32);
    fn glReadPixels(x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, data: *mut c_void);
    fn glGetError() -> u32;
}
const W: i32 = 160;
const H: i32 = 96;
const SEC: i64 = 1_000_000_000;
struct Surface {
    d: Handle,
    s: Handle,
    c: Handle,
}
impl Surface {
    fn open() -> Self {
        unsafe {
            type Get = unsafe extern "C" fn(u32, Handle, *const i32) -> Handle;
            let sym = eglGetProcAddress(c"eglGetPlatformDisplayEXT".as_ptr()).unwrap();
            let get = std::mem::transmute::<unsafe extern "C" fn(), Get>(sym);
            let d = get(0x31dd, null_mut(), null());
            assert!(!d.is_null() && eglInitialize(d, null_mut(), null_mut()) != 0);
            assert_ne!(eglBindAPI(0x30a2), 0);
            let params = [
                0x3033, 1, 0x3040, 8, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3038,
            ];
            let mut config = null_mut();
            let mut n = 0;
            assert!(eglChooseConfig(d, params.as_ptr(), &mut config, 1, &mut n) != 0 && n > 0);
            let attribs = [0x3098, 4, 0x30fb, 3, 0x30fd, 1, 0x3038];
            let c = eglCreateContext(d, config, null_mut(), attribs.as_ptr());
            assert!(!c.is_null());
            let dims = [0x3057, W, 0x3056, H, 0x3038];
            let s = eglCreatePbufferSurface(d, config, dims.as_ptr());
            assert!(!s.is_null());
            assert_ne!(eglMakeCurrent(d, s, s, c), 0);
            Self { d, s, c }
        }
    }
    fn pixels(&self) -> Vec<u8> {
        let mut buf = vec![0u8; (W * H * 4) as usize];
        unsafe {
            glBindFramebuffer(0x8d40, 0);
            glReadBuffer(0x0405);
            glReadPixels(0, 0, W, H, 0x1908, 0x1401, buf.as_mut_ptr().cast());
            assert_eq!(glGetError(), 0);
        }
        let stride = (W * 4) as usize;
        buf.chunks_exact(stride).rev().flatten().copied().collect()
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            eglMakeCurrent(self.d, null_mut(), null_mut(), null_mut());
            eglDestroySurface(self.d, self.s);
            eglDestroyContext(self.d, self.c);
            eglTerminate(self.d);
        }
    }
}
struct Desktop<'a> {
    surface: &'a Surface,
    begin: usize,
    swaps: usize,
    fd: i32,
    ready: bool,
    size: [i32; 2],
    back: Vec<u8>,
}
impl Host for Desktop<'_> {
    fn outputs(&self) -> Result<Vec<Output>, String> {
        Ok(vec![Output {
            name: "eDP-1".into(),
            size: self.size,
            ready: self.ready,
        }])
    }
    fn begin(&mut self, name: &str) -> Result<(), String> {
        assert_eq!(name, "eDP-1");
        self.begin += 1;
        assert_ne!(
            unsafe {
                eglMakeCurrent(
                    self.surface.d,
                    self.surface.s,
                    self.surface.s,
                    self.surface.c,
                )
            },
            0
        );
        Ok(())
    }
    fn present(&mut self, name: &str) -> Result<(), String> {
        assert_eq!(name, "eDP-1");
        self.swaps += 1;
        self.back = self.surface.pixels();
        assert_ne!(unsafe { eglSwapBuffers(self.surface.d, self.surface.s) }, 0);
        Ok(())
    }
    fn dispatch(&mut self, fd: i32, _: i32) -> Result<(), String> {
        self.fd = fd;
        Ok(())
    }
    fn name(&self) -> &'static str {
        "pbuffer-mock-host"
    }
}
#[derive(Clone, Default)]
struct Peer(Rc<RefCell<Vec<Value>>>);
impl ReplyPeer for Peer {
    fn reply(&self, body: &[u8]) {
        self.0
            .borrow_mut()
            .push(serde_json::from_slice(body).unwrap());
    }
}
struct MockControl {
    peer: Peer,
    packet: Cell<Option<&'static [u8]>>,
}
impl Control for MockControl {
    type Peer = Peer;
    fn raw_fd(&self) -> i32 {
        87
    }
    fn accept_one(&self) -> Event<Peer> {
        self.packet
            .take()
            .map_or(Event::Empty, |bytes| Event::Packet {
                peer: self.peer.clone(),
                bytes: bytes.to_vec(),
            })
    }
}
fn opt(args: &[&str]) -> Options {
    Options::parse_for(
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        false,
    )
    .unwrap()
}
fn resize_near_commit(root: PathBuf, trace: PathBuf) {
    let surface = Surface::open();
    let token = unsafe { Offscreen::borrow_current() }.unwrap();
    let host = Desktop {
        surface: &surface,
        begin: 0,
        swaps: 0,
        fd: -1,
        ready: true,
        size: [W, H],
        back: Vec::new(),
    };
    let mut runtime = Runtime::new(host, &token, root.clone(), Settings::default(), Mode::Inline);
    let peer = Peer::default();
    let quit = Quit::default();
    runtime.open_trace(trace.clone()).unwrap();
    runtime.tick_with_clock(|| 0).unwrap();
    let video = root.join("examples/media/motion.mp4");
    runtime
        .issue_at(
            peer,
            opt(&["set", video.to_str().unwrap(), "--transition", "wipe"]),
            &quit,
            SEC,
        )
        .unwrap();
    runtime.tick_with_clock(|| SEC).unwrap();
    // While still inside the "start a real effect at zero" tolerance, resize
    // rebuilds a direct (no-effect) scene, so the media age is preserved.
    runtime.host.size = [W - 8, H];
    runtime.tick_with_clock(|| SEC + 1_500_000).unwrap();
    let screen = &runtime.engine.screens["eDP-1"];
    assert_eq!(screen.source.as_ref().unwrap().borrow().origin, SEC);
    assert_eq!(screen.scene.as_ref().unwrap().scene.state.t, 2.8);
    assert_eq!(runtime.host.swaps, 2);
    drop(runtime); // flush trace
    let trace = std::fs::read_to_string(trace).unwrap();
    let rows = trace.lines().skip(1).collect::<Vec<_>>();
    assert_eq!(rows.len(), 2);
    let elapsed = |row: &str| row.split(',').nth(2).unwrap().parse::<f64>().unwrap();
    assert_eq!(elapsed(rows[0]), 0.);
    assert_eq!(elapsed(rows[1]), 0.0015);
    println!("Real FFmpeg/EGL resize: original media clock preserved; wipe starts at 0, direct resize samples 1.5 ms.");
}

// Scope this regression to an explicit test invocation on a Linux runner.
// Every case uses the same production runtime, real FFmpeg and software GL.
fn trace_sink_contract(root: &std::path::Path, scratch: &std::path::Path) {
    fn run(root: &std::path::Path, sink: Option<&std::path::Path>) -> Result<(usize, u64), String> {
        let surface = Surface::open();
        let token = unsafe { Offscreen::borrow_current()? };
        let host = Desktop { surface: &surface, begin: 0, swaps: 0, fd: -1, ready: true,
                             size: [W,H], back: Vec::new() };
        let mut rt = Runtime::<_, Peer>::new(host, &token, root.into(), Settings::default(), Mode::Inline);
        if let Some(p) = sink { rt.open_trace(p.into())?; }
        rt.tick_with_clock(|| 0)?;
        let movie = root.join("examples/media/motion.mp4");
        rt.issue_at(Peer::default(), opt(&["set", movie.to_str().unwrap(), "--transition", "none", "--fps", "30"]), &Quit::default(), SEC)?;
        for i in 0..400 { rt.tick_with_clock(|| SEC + 40_000_000*i)?; }
        let reported = rt.snapshot()["outputs"][0]["frames"].as_u64().unwrap();
        Ok((rt.host.swaps, reported))
    }
    assert!(scratch.is_dir());
    let regular = scratch.join("trace.csv");
    // Require a new case file; never truncate an existing trace or user file.
    std::fs::File::options().write(true).create_new(true).open(&regular).unwrap();
    let absent_parent = scratch.join("absent-parent");
    assert!(!absent_parent.exists());
    assert_eq!(run(root, Some(&absent_parent.join("trace.csv"))).unwrap_err(),"Cannot open GLYPHFALL_TRACE");
    let ordinary = run(root, Some(&regular)).unwrap();
    let failed = run(root, Some(std::path::Path::new("/dev/full"))).unwrap();
    let disabled = run(root, None).unwrap();
    assert_eq!(ordinary, (400,400));
    assert_eq!(failed, ordinary); assert_eq!(disabled, ordinary);
    assert_eq!(std::fs::read_to_string(regular).unwrap().lines().count(),401);
    println!("Trace observer: file, /dev/full and disabled runs each presented {} frames and reported {}; opening an invalid path still failed.",ordinary.0,ordinary.1);
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().expect("pinned resource root"));
    if let Some(trace) = args.next() {
        if trace == "--trace-sinks" {
            let scratch = PathBuf::from(args.next().expect("fresh private test directory"));
            assert!(args.next().is_none());
            return trace_sink_contract(&root, &scratch);
        }
        return resize_near_commit(root, PathBuf::from(trace));
    }
    let surface = Surface::open();
    let token = unsafe { Offscreen::borrow_current() }.unwrap();
    assert!(unsafe { Offscreen::borrow_current() }.is_err());
    let desktop = Desktop {
        surface: &surface,
        begin: 0,
        swaps: 0,
        fd: -1,
        ready: true,
        size: [W, H],
        back: Vec::new(),
    };
    let mut runtime = Runtime::new(
        desktop,
        &token,
        root.clone(),
        Settings::default(),
        Mode::Inline,
    );
    let control = MockControl {
        peer: Peer::default(),
        packet: Cell::new(Some(br#"{"version":1,"args":["status"]}"#)),
    };
    let quit = Quit::default();
    assert_eq!(runtime.tick_with_clock(|| 1).unwrap(), 1000);
    serve_one(&control, &mut runtime, &quit);
    assert_eq!(control.peer.0.borrow()[0]["outputs"][0]["phase"], "empty");
    let image = root.join("examples/media/landscape.png");
    let video = root.join("examples/media/motion.mp4");
    runtime
        .issue_at(
            control.peer.clone(),
            opt(&["set", image.to_str().unwrap(), "--transition", "none"]),
            &quit,
            SEC,
        )
        .unwrap();
    assert_eq!(control.peer.0.borrow().len(), 1);
    runtime.tick_with_clock(|| SEC).unwrap();
    assert_eq!(control.peer.0.borrow()[1], json!({"id":1,"ok":true}));
    let pixels = &runtime.host.back;
    assert_eq!(pixels.len(), (W * H * 4) as usize);
    let first = pixels.clone();
    let snapshot = runtime.engine.screens["eDP-1"]
        .scene
        .as_ref()
        .unwrap()
        .scene
        .rgba_readback(true)
        .unwrap();
    assert_eq!(first, snapshot);
    assert_eq!(runtime.tick_with_clock(|| 2 * SEC).unwrap(), 1000);
    assert_eq!(runtime.host.swaps, 1);
    runtime
        .issue_at(
            control.peer.clone(),
            opt(&["set", video.to_str().unwrap(), "--transition", "wipe"]),
            &quit,
            2 * SEC,
        )
        .unwrap();
    // In Wayland a configured surface can be waiting on a frame callback.
    // Commit and acknowledge the state, but do not bind or swap until ready.
    runtime.host.ready = false;
    // A scheduled tick enters at 2s; the clock rolls forward before the
    // all-target commit. The engine oracle separately charges each prepare.
    // With unchanged geometry, the first two reads are pause and the rotation check.
    let finish = 2 * SEC + 75_000_000;
    let tick_entry = Cell::new(2_u8);
    runtime
        .tick_with_clock(|| {
            let remaining = tick_entry.get();
            tick_entry.set(remaining.saturating_sub(1));
            if remaining == 0 { finish } else { 2 * SEC }
        })
        .unwrap();
    let screen = &runtime.engine.screens["eDP-1"];
    assert_eq!(screen.source.as_ref().unwrap().borrow().origin, finish);
    assert_eq!((screen.due, screen.transition_origin), (finish, finish));
    assert_eq!(runtime.host.swaps, 1);
    assert_eq!(control.peer.0.borrow()[2], json!({"id":2,"ok":true}));
    runtime.host.ready = true;
    runtime.tick_with_clock(|| finish).unwrap();
    let screen = &runtime.engine.screens["eDP-1"];
    assert_eq!(screen.scene.as_ref().unwrap().scene.state.t, 0.);
    assert_eq!(screen.picture.as_ref().unwrap().pts, 0.);
    runtime.tick_with_clock(|| 3 * SEC).unwrap();
    assert_eq!(runtime.host.swaps, 3);
    assert_ne!(runtime.host.back, first);
    let second = runtime.engine.screens["eDP-1"]
        .scene
        .as_ref()
        .unwrap()
        .scene
        .rgba_readback(true)
        .unwrap();
    assert_eq!(runtime.host.back, second);
    runtime
        .issue_at(control.peer.clone(), opt(&["pause"]), &quit, 3 * SEC)
        .unwrap();
    assert_eq!(runtime.tick_with_clock(|| 4 * SEC).unwrap(), 1000);
    assert_eq!(runtime.host.swaps, 3);
    runtime
        .issue_at(
            control.peer.clone(),
            opt(&["adjust", "--mono"]),
            &quit,
            4 * SEC,
        )
        .unwrap();
    runtime.tick_with_clock(|| 4 * SEC).unwrap();
    assert_eq!(runtime.host.swaps, 4);
    let snap = runtime.snapshot();
    assert_eq!(snap["outputs"][0]["frames"], 4);
    assert_eq!(snap["outputs"][0]["fps"], 0.);
    assert_eq!(snap["outputs"][0]["settings"]["mono"], true);
    assert_eq!(snap["outputs"][0]["id"], 2);
    control
        .packet
        .set(Some(br#"{"version":1,"args":["stop"]}"#));
    run_loop(&control, &mut runtime, &quit, || false).unwrap();
    assert!(quit.requested());
    assert_eq!(runtime.host.fd, 87);
    assert_eq!(runtime.host.begin, runtime.host.swaps);
    assert_eq!(control.peer.0.borrow().last().unwrap(), &json!({"ok":true}));
    drop(runtime);
    drop(token);
    let second_token = unsafe { Offscreen::borrow_current() }.unwrap();
    drop(second_token);
    println!("Production tick + real FFmpeg/EGL mock host: 4 direct GL blits/swaps, exact back-buffer pixels for still/video, 75ms delayed transition starting at t=0 and PTS=0, pause/edit, deferred replies, status/stop, frame-callback readiness gating and forwarded fd 87.");
}
