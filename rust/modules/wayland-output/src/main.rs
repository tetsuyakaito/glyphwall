use glyphfall_wayland_state::{Action, DispatchIo, Event, Flush, Global, Size, State};
use std::io::{self, BufRead};
#[derive(Default)]
struct Driver {
    prepare: i32,
    flush: i32,
    wait: i16,
    read: i32,
    pending: i32,
    queued: u32,
    logs: Vec<String>,
}
fn connection_error() -> String {
    "Wayland compositor disconnected or protocol error".into()
}
impl DispatchIo for Driver {
    fn prepare_read(&mut self) -> bool {
        self.logs.push("prepare_read".into());
        self.prepare >= 0
    }
    fn flush(&mut self) -> Result<Flush, String> {
        self.logs.push("flush".into());
        match self.flush {
            -1 => Ok(Flush::WouldBlock),
            v if v < 0 => Err(connection_error()),
            _ => Ok(Flush::Sent),
        }
    }
    fn wait(&mut self, fd: i32, ms: i32, w: bool) -> Result<i16, String> {
        self.logs.push(format!("wait {fd} {ms} {}", i32::from(w)));
        if self.wait < 0 {
            Err("poll desktop".into())
        } else {
            Ok(self.wait)
        }
    }
    fn cancel_read(&mut self) {
        self.logs.push("cancel_read".into());
    }
    fn read_events(&mut self) -> Result<(), String> {
        self.logs.push("read_events".into());
        if self.read < 0 {
            Err(connection_error())
        } else {
            Ok(())
        }
    }
    fn pending(&mut self) -> Result<Vec<Event>, String> {
        self.logs.push("pending".into());
        if self.pending < 0 {
            return Err(connection_error());
        }
        Ok(if self.queued > 0 {
            vec![Event::Configure(self.queued, 99, Size::new(449, 297))]
        } else {
            vec![]
        })
    }
}
fn wire(a: Action) -> String {
    use Action::*;
    match a {
        BindGlobal(g, id, v) => format!("global {} {id} {v}", g.interface()),
        OutputListener(id) => format!("output_listener {id}"),
        Surface(_) => "surface".into(),
        LayerBackground(id) => format!("layer {id} 0 glyphfall"),
        LayerListener(id) => format!("layer_listener {id}"),
        LayerSize(id, v) => format!("layer_size {id} {} {}", v.w, v.h),
        LayerAnchor(id, v) => format!("anchor {id} {v}"),
        ExclusiveZone(id, v) => format!("exclusive {id} {v}"),
        Keyboard(id, v) => format!("keyboard {id} {v}"),
        InputRegionEmpty(id) => format!("empty_input {id}"),
        Viewport(id) => format!("viewport {id}"),
        Commit(id) => format!("commit {id}"),
        Ack(id, v) => format!("ack {id} {v}"),
        Destination(id, v) => format!("destination {id} {} {}", v.w, v.h),
        BufferScale(id, v) => format!("scale {id} {v}"),
        ResizeWindow(id, v) => format!("resize {id} {} {}", v.w, v.h),
        CreateWindow(id, v) => format!("window {id} {} {}", v.w, v.h),
        CreateEglSurface(id) => format!("egl_surface {id}"),
        BindEgl(id) => format!("bind_egl {}", id.unwrap_or(0)),
        RequestFrame(id) => format!("request_frame {id}"),
        FrameListener(id) => format!("frame_listener {id}"),
        Swap(id) => format!("swap {id}"),
        ReleaseEgl(id) => format!("release_egl {id}"),
        DestroyWindow(id) => format!("destroy_window {id}"),
        DestroyCallback(id) => format!("destroy_callback {id}"),
        DestroyViewport(id) => format!("destroy_viewport {id}"),
        DestroyLayer(id) => format!("destroy_layer {id}"),
        DestroySurface(id) => format!("destroy_surface {id}"),
        ReleaseOutput(id) => format!("release_output {id}"),
        DestroyOutput(id) => format!("destroy_output {id}"),
    }
}
fn main() {
    let mut state = State::default();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut i = line.split_ascii_whitespace();
        let op = i.next().unwrap();
        let mut ops = vec![];
        let mut logs = vec![];
        let r: Result<(), String> = (|| {
            match op {
                "RESET" => state = State::default(),
                "GLOBAL" => {
                    let g = match i.next().unwrap() {
                        "wl_compositor" => Global::Compositor,
                        "zwlr_layer_shell_v1" => Global::LayerShell,
                        "wp_viewporter" => Global::Viewporter,
                        "wl_output" => Global::Output,
                        _ => panic!("unknown global"),
                    };
                    state.event(
                        Event::Global(
                            g,
                            i.next().unwrap().parse().unwrap(),
                            i.next().unwrap().parse().unwrap(),
                        ),
                        &mut ops,
                    );
                }
                "UPDATE" => state.update(&mut ops)?,
                "DRAIN" => state.drain(&mut ops),
                "DISPATCH" => {
                    let v: Vec<i32> = i.map(|s| s.parse().unwrap()).collect();
                    let mut io = Driver {
                        prepare: v[0],
                        flush: v[1],
                        wait: v[2] as i16,
                        read: v[3],
                        pending: v[4],
                        queued: v[7] as u32,
                        logs: vec![],
                    };
                    let out = state.dispatch(&mut io, v[5], v[6], &mut ops);
                    logs = io.logs;
                    out?;
                }
                "BEGIN" | "PRESENT" | "WINDOW_ERROR" | "EGL_ERROR" | "SWAP_ERROR" => {
                    let id = state.output_id(i.next().unwrap())?;
                    let mut driver = |a: Action| -> Result<(), String> {
                        let fail = match (&a, op) {
                            (Action::CreateWindow(..), "WINDOW_ERROR") => {
                                Some("Cannot create Wayland EGL window")
                            }
                            (Action::CreateEglSurface(..), "EGL_ERROR") => {
                                Some("Cannot create Wayland EGL surface")
                            }
                            (Action::Swap(..), "SWAP_ERROR") => Some("Desktop presentation failed"),
                            _ => None,
                        };
                        ops.push(a);
                        if let Some(e) = fail {
                            Err(e.into())
                        } else {
                            Ok(())
                        }
                    };
                    if op == "PRESENT" || op == "SWAP_ERROR" {
                        state.present_with(id, &mut driver)?;
                    } else {
                        state.begin_with(id, &mut driver)?;
                    }
                }
                _ => {
                    let id = i.next().unwrap().parse().unwrap();
                    let v: Vec<_> = i.collect();
                    let n = |x: usize| v[x].parse::<i32>().unwrap();
                    state.event(
                        match op {
                            "GEOM" => Event::Geometry(id, n(0)),
                            "MODE" => Event::Mode(id, n(0) != 0, Size::new(n(1), n(2))),
                            "DONE" => Event::Announced(id),
                            "SCALE" => Event::Scale(id, n(0)),
                            "NAME" => Event::Name(id, v[0].into()),
                            "CONFIG" => Event::Configure(id, n(0) as u32, Size::new(n(1), n(2))),
                            "CLOSE" | "REMOVE" => Event::Close(id),
                            "FRAME" => Event::Frame(id),
                            _ => panic!("unknown operation"),
                        },
                        &mut ops,
                    );
                }
            }
            Ok(())
        })();
        for l in logs {
            print!("{l}|");
        }
        for o in ops {
            print!("{}|", wire(o));
        }
        if let Err(e) = r {
            print!("ERR {e}|");
        }
        for o in state.outputs() {
            print!(
                "OUT {} {} {} {}|",
                o.name,
                o.size.w,
                o.size.h,
                i32::from(o.ready)
            );
        }
        println!();
    }
}
