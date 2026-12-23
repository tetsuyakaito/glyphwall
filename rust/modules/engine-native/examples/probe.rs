// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_linux_daemon_control::ReplyPeer;
use glyphfall_linux_engine_state::EngineState;
use glyphfall_linux_headless_engine::{draw_output, Mode, NativeBackend};
use glyphfall_offscreen::gl::Offscreen;
use glyphwall_settings::{Options, Settings};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    io::{self, BufRead},
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};
#[derive(Clone)]
struct Peer(Rc<RefCell<Vec<Value>>>);
impl ReplyPeer for Peer {
    fn reply(&self, bytes: &[u8]) {
        self.0
            .borrow_mut()
            .push(serde_json::from_slice(bytes).unwrap());
    }
}
const ALPHABET: &[u8; 16] = b"0123456789abcdef";
fn hex(bytes: &[u8]) -> String {
    let mut out = Vec::with_capacity(bytes.len() * 2);
    for &v in bytes {
        out.push(ALPHABET[(v >> 4) as usize]);
        out.push(ALPHABET[(v & 15) as usize]);
    }
    String::from_utf8(out).unwrap()
}
fn run(root: &PathBuf, egl: &Offscreen, inputs: &Value, mode: Mode) -> Value {
    let mut e = EngineState::new(
        NativeBackend::new(egl, root.clone(), mode),
        Settings::default(),
    );
    let mut out = Vec::new();
    let peer = Peer(Rc::default());
    for op in inputs.as_array().unwrap() {
        let stamp = op["t"].as_i64().unwrap_or(0);
        let mut values = Value::Null;
        let result = match op["op"].as_str().unwrap() {
            "outputs" => e.update_outputs(
                &serde_json::from_value::<Vec<(String, [i32; 2])>>(op["outputs"].clone()).unwrap(),
                stamp,
            ),
            "set" | "adjust" => {
                let options = Options::parse_for(
                    &serde_json::from_value::<Vec<String>>(op["args"].clone()).unwrap(),
                    false,
                )
                .unwrap();
                if options.command == "set" {
                    e.set_file(Some(peer.clone()), &options)
                } else {
                    e.adjust(&options, stamp)
                }
            }
            "prepare" => {
                if matches!(mode, Mode::Prefetch) {
                    let start = Instant::now();
                    loop {
                        let r = e.prepare(stamp);
                        if r.is_err() || e.pending.is_none() {
                            break r;
                        }
                        if start.elapsed() > Duration::from_secs(8) {
                            break Err("Native prefetch readiness timed out".into());
                        }
                        std::thread::sleep(Duration::from_millis(2));
                    }
                } else {
                    e.prepare(stamp)
                }
            }
            "pause" => e.manual_pause_command(op["command"].as_str().unwrap(), stamp),
            "draw" => draw_output(&mut e, op["output"].as_str().unwrap(), stamp).map(|view| {
                if let Some(frame) = view {
                    let stage = frame.stage;
                    values = json!([
                        frame.request_id,
                        frame.pts,
                        stage.a,
                        stage.b,
                        stage.mix,
                        stage.t,
                        stage.phase,
                        hex(&frame.rgba),
                        hex(&frame.grids)
                    ]);
                }
            }),
            _ => panic!(),
        };
        out.push(json!([
            result.err(),
            std::mem::take(&mut *peer.0.borrow_mut()),
            values
        ]));
    }
    json!(out)
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().unwrap());
    let mode = if matches!(
        args.next().as_deref().and_then(|s| s.to_str()),
        Some("--prefetch")
    ) {
        Mode::Prefetch
    } else {
        Mode::Inline
    };
    let egl = Offscreen::new().unwrap();
    for line in io::stdin().lock().lines() {
        let input: Value = serde_json::from_str(&line.unwrap()).unwrap();
        println!("{}", run(&root, &egl, &input, mode));
    }
}
