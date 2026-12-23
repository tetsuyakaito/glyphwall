// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_linux_daemon_control::{
    load_defaults_at, run_loop,
    status::{Playback, Screen, Stage, Status},
    Control, Engine, Event, Quit, ReplyPeer,
};
use glyphwall_settings::{parse_config, serialize_settings, Options};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    io::{self, BufRead},
    path::Path,
    rc::Rc,
};

type Trace = Rc<RefCell<Vec<Value>>>;
#[derive(Clone)]
struct Peer {
    id: usize,
    trace: Trace,
}
impl ReplyPeer for Peer {
    fn reply(&self, out: &[u8]) {
        self.trace.borrow_mut().push(json!([
            "reply",
            self.id,
            String::from_utf8(out.to_vec()).unwrap()
        ]));
    }
}
struct Socket {
    inputs: Vec<Value>,
    cursor: Cell<usize>,
    trace: Trace,
}
impl Control for Socket {
    type Peer = Peer;
    fn raw_fd(&self) -> i32 {
        42
    }
    fn accept_one(&self) -> Event<Peer> {
        let i = self.cursor.get();
        self.cursor.set(i + 1);
        self.trace.borrow_mut().push(json!(["accept", i]));
        let p = Peer {
            id: i,
            trace: self.trace.clone(),
        };
        match self.inputs.get(i) {
            None | Some(Value::Null) => Event::Empty,
            Some(v) if v.get("transport_error").is_some() => Event::Failed {
                peer: p,
                message: v["transport_error"].as_str().unwrap().into(),
            },
            Some(v) => Event::Packet {
                peer: p,
                bytes: serde_json::to_vec(v).unwrap(),
            },
        }
    }
}
struct Runtime<'a> {
    q: &'a Value,
    trace: Trace,
    tick: usize,
    quit: &'a Quit,
    delayed: Option<Peer>,
}
impl Engine<Peer> for Runtime<'_> {
    fn start(&mut self, _: &Options) -> Result<(), String> {
        Ok(())
    }
    fn tick(&mut self, quit: &Quit) -> Result<i32, String> {
        self.tick += 1;
        self.trace.borrow_mut().push(json!(["tick", self.tick]));
        if let Some(peer) = self.delayed.take() {
            peer.reply(br#"{"prepared":true}"#);
        }
        if self.q["stop_tick"].as_u64() == Some(self.tick as u64) {
            quit.request();
        }
        Ok([4, 1000, 5, 0][(self.tick - 1) % 4])
    }
    fn dispatch_desktop(&mut self, fd: i32, timeout: i32) -> Result<(), String> {
        self.trace
            .borrow_mut()
            .push(json!(["dispatch", fd, timeout]));
        if self.q["stop_dispatch"].as_u64() == Some(self.tick as u64) {
            self.quit.request();
        }
        Ok(())
    }
    fn command(&mut self, peer: Peer, o: Options, quit: &Quit) -> Result<(), String> {
        self.trace
            .borrow_mut()
            .push(json!(["command", o.command, o.paths, o.values]));
        match o.command.as_str() {
            "stop" => quit.request(),
            "adjust" => return Err("Engine rejected adjustment".into()),
            "set" => {
                self.delayed = Some(peer);
                return Ok(());
            }
            _ => {}
        }
        peer.reply(br#"{"ok":true}"#);
        Ok(())
    }
}
fn mock_loop(q: &Value) -> Value {
    let trace: Trace = Default::default();
    let quit = Quit::default();
    if q["already_quit"].as_bool().unwrap_or(false) {
        quit.request();
    }
    let addr = Socket {
        inputs: q["inputs"].as_array().cloned().unwrap_or_default(),
        cursor: Cell::new(0),
        trace: trace.clone(),
    };
    let mut runtime = Runtime {
        q,
        trace: trace.clone(),
        tick: 0,
        quit: &quit,
        delayed: None,
    };
    let checks = Cell::new(0u64);
    run_loop(&addr, &mut runtime, &quit, || {
        checks.set(checks.get() + 1);
        q["signal_check"].as_u64() == Some(checks.get())
    })
    .unwrap();
    let events = trace.borrow().clone();
    json!(events)
}

fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.)
}
fn i(v: &Value, k: &str) -> i32 {
    v[k].as_i64().unwrap_or(0) as i32
}
fn u(v: &Value, k: &str) -> u64 {
    v[k].as_u64().unwrap_or(0)
}
fn b(v: &Value, k: &str) -> bool {
    v[k].as_bool().unwrap_or(false)
}
fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").into()
}

fn mock_status(q: &Value) -> Value {
    let mut status = Status {
        backend: s(q, "backend"),
        gpu: q["gpu"].as_str().map(str::to_owned),
        paused: b(q, "paused"),
        manual_paused: b(q, "manual"),
        reason: s(q, "reason"),
        unloaded: b(q, "unloaded"),
        fps_cap: i(q, "fps_cap"),
        pending: s(q, "pending"),
        request_id: u(q, "request"),
        last_error: s(q, "error"),
        playlist: s(q, "folder"),
        playlist_count: u(q, "count") as usize,
        playlist_active: b(q, "active"),
        playlist_index: u(q, "index") as usize,
        playlist_output: s(q, "playlist_output"),
        interval_minutes: i(q, "minutes"),
        ..Status::default()
    };
    for (name, v) in q["screens"].as_object().unwrap() {
        status.screens.insert(
            name.clone(),
            Screen {
                size: [i(v, "w"), i(v, "h")],
                fps: f(v, "fps"),
                frames: u(v, "frames"),
                late: u(v, "late"),
                present_ms: f(v, "present"),
                picture_pts: v["picture"].as_f64(),
                position: f(v, "position"),
                playback: v["playback"].as_object().map(|_| {
                    let p = &v["playback"];
                    Playback {
                        source: s(p, "source"),
                        id: u(p, "id"),
                        still: p["still"].as_bool(),
                        settings: parse_config(&p["settings"]).unwrap(),
                    }
                }),
                stage: v["stage"].as_object().map(|_| {
                    let g = &v["stage"];
                    Stage {
                        a: i(g, "a"),
                        b: i(g, "b"),
                        mix: f(g, "mix") as f32,
                        t: f(g, "t"),
                        phase: s(g, "phase"),
                    }
                }),
            },
        );
    }
    status.snapshot()
}

fn main() {
    for line in io::stdin().lock().lines() {
        let q: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let result = match q["kind"].as_str().unwrap() {
            "loop" => mock_loop(&q),
            "status" => mock_status(&q),
            "config" => {
                let o = Options::parse_for(
                    &serde_json::from_value::<Vec<String>>(q["args"].clone()).unwrap(),
                    false,
                );
                match o.and_then(|o| load_defaults_at(Path::new(q["file"].as_str().unwrap()), &o)) {
                    Ok(s) => serialize_settings(&s),
                    Err(e) => json!({"error":e}),
                }
            }
            _ => panic!(),
        };
        println!("{result}");
    }
}
