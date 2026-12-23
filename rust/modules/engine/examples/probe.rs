// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_linux_daemon_control::ReplyPeer;
use glyphfall_linux_engine_state::{Backend, EngineState, FolderSelection, Playback};
use glyphwall_settings::{serialize_settings, Options, Settings};
use serde_json::{json, Value};
use std::path::PathBuf;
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
    fn reply(&self, body: &[u8]) {
        self.trace.borrow_mut().push(json!([
            "reply",
            self.id,
            serde_json::from_slice::<Value>(body).unwrap()
        ]));
    }
}
struct Mock {
    clock: Rc<Cell<i64>>,
    prepare_cost_ns: i64,
    scene_cost_ns: i64,
    handoff_cost_ns: i64,
    trace: Trace,
    serial: u64,
    stall: bool,
    stream_error: bool,
    reject_width: i32,
    opening_error: bool,
}
impl Mock {
    fn log(&self, row: Value) {
        self.trace.borrow_mut().push(row);
    }
}
impl Backend for Mock {
    type Stream = u64;
    type Frame = u64;
    type Scene = [i32; 2];
    type Prepared = ();
    fn open_stream(&mut self, p: &Path) -> Result<u64, String> {
        self.log(json!(["open", p]));
        if self.opening_error {
            return Err("Mock open failed".into());
        }
        self.serial += 1;
        Ok(self.serial)
    }
    fn stream_error(&mut self, _: &u64) -> Option<String> {
        self.stream_error.then(|| "Mock decode failed".into())
    }
    fn frame(&mut self, stream: &u64, seconds: f64) -> Result<Option<u64>, String> {
        self.log(json!(["frame", stream, seconds]));
        Ok((!self.stall).then_some(*stream))
    }
    fn new_scene(&mut self, _: &str, size: [i32; 2]) -> Result<[i32; 2], String> {
        self.clock.set(self.clock.get() + self.scene_cost_ns);
        self.log(json!(["new", size]));
        Ok(size)
    }
    fn scene_size(&self, scene: &[i32; 2]) -> [i32; 2] {
        *scene
    }
    fn prepare(
        &mut self,
        scene: &mut [i32; 2],
        frame: Option<&u64>,
        draw: Settings,
    ) -> Result<(), String> {
        self.clock.set(self.clock.get() + self.prepare_cost_ns);
        self.log(json!(["prepare", scene, frame, serialize_settings(&draw)]));
        if scene[0] == self.reject_width {
            return Err("Mock prepare failed".into());
        }
        Ok(())
    }
    fn handoff(&mut self, scene: &mut [i32; 2], _: (), draw: Settings) {
        self.clock.set(self.clock.get() + self.handoff_cost_ns);
        self.log(json!(["handoff", scene, serialize_settings(&draw)]));
    }
}
fn playback(play: &Playback<u64>) -> Value {
    json!([
        play.path,
        play.settings.into_json(),
        play.stream,
        play.origin,
        play.id
    ])
}
trait SettingsJson {
    fn into_json(self) -> Value;
}
impl SettingsJson for Settings {
    fn into_json(self) -> Value {
        serialize_settings(&self)
    }
}
fn folder(folder: &FolderSelection) -> Value {
    json!([
        folder.deck.directory(),
        folder.deck.files(),
        folder.deck.index(),
        folder.deck.order(),
        folder.deck.position(),
        folder.minutes,
        folder.settings.map(SettingsJson::into_json),
        folder.output
    ])
}
fn path_state(engine: &EngineState<Mock, Peer>) -> Value {
    let screens = engine
        .screens
        .iter()
        .map(|(name, s)| {
            json!([
                name,
                s.size,
                s.scene,
                s.source.as_ref().map(|p| playback(&p.borrow())),
                s.due,
                s.shown,
                s.transition_origin,
                s.dirty,
                s.picture
            ])
        })
        .collect::<Vec<_>>();
    json!({
        "screens":screens,"common":engine.common.as_ref().map(|p|playback(&p.borrow())),
        "pending":engine.pending.as_ref().map(|p|json!([p.output,playback(&p.next.borrow()),p.reply.as_ref().map(|p|p.id),p.folder.as_ref().map(folder)])),
        "request":engine.request,"last_error":engine.last_error,"paused":engine.paused,
        "frozen":engine.frozen,"manual":engine.manual,"rotation":engine.rotate_at,
        "minutes":engine.playlist_minutes,"playlist":engine.playlist_settings.map(SettingsJson::into_json),
        "playlist_out":engine.playlist_output,
        "deck":[engine.playlist.directory(),engine.playlist.files(),engine.playlist.index(),
            engine.playlist.order(),engine.playlist.position()],
        "retry":engine.retry.as_ref().map(folder),"failed_steps":engine.failed_steps,
    })
}
fn new_engine(trace: Trace) -> EngineState<Mock, Peer> {
    let mut engine = EngineState::new(
        Mock {
            clock: Default::default(),
            prepare_cost_ns: 0,
            scene_cost_ns: 0,
            handoff_cost_ns: 0,
            trace: trace.clone(),
            serial: 0,
            stall: false,
            stream_error: false,
            reject_width: -1,
            opening_error: false,
        },
        Settings::default(),
    );
    engine.set_shuffle_seed(93811);
    engine
}
fn run(q: &Value, state_file: &std::path::Path) -> Value {
    let trace: Trace = Default::default();
    let mut engine = new_engine(trace.clone());
    engine.configure_playlist_file(state_file.to_path_buf());
    let mut snapshots = Vec::new();
    for (i, op) in q.as_array().unwrap().iter().enumerate() {
        let wall = op["t"].as_i64().unwrap_or(0);
        let clock = engine.backend.clock.clone();
        clock.set(wall);
        engine.backend.prepare_cost_ns = op["prepare_ns"].as_i64().unwrap_or(0);
        engine.backend.scene_cost_ns = op["scene_ns"].as_i64().unwrap_or(0);
        engine.backend.handoff_cost_ns = op["handoff_ns"].as_i64().unwrap_or(0);
        let value_as_str = |key: &str| op[key].as_str().unwrap_or("");
        let mut event = Value::Null;
        let result = match value_as_str("op") {
            "outputs" => {
                let xs: Vec<(String, [i32; 2])> =
                    serde_json::from_value(op["outputs"].clone()).unwrap();
                engine.update_outputs_with_clock(&xs, || clock.get())
            }
            "set" | "playlist" | "next" | "prev" | "rotation" | "adjust" => {
                let args: Vec<String> = serde_json::from_value(op["args"].clone()).unwrap();
                Options::parse_for(&args, false).and_then(|options| {
                    match options.command.as_str() {
                        "adjust" => engine.adjust_with_clock(&options, || clock.get()),
                        "rotation" => engine.rotation_command(&options, wall),
                        _ => {
                            let peer = (!op["quiet"].as_bool().unwrap_or(false)).then_some(Peer {
                                id: i,
                                trace: trace.clone(),
                            });
                            engine.select(peer, &options, wall)
                        }
                    }
                })
            }
            "tick" => {
                event = json!(engine.rotation_and_prepare_with_clock(|| clock.get()));
                Ok(())
            }
            "restore" => {
                let path = op["file"]
                    .as_str()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| state_file.to_path_buf());
                engine.configure_playlist_file(path);
                Ok(())
            }
            "saved" => {
                event = std::fs::read(state_file)
                    .ok()
                    .map(|b| serde_json::from_slice(&b).unwrap())
                    .unwrap_or(Value::Null);
                Ok(())
            }
            "reload" => {
                engine = new_engine(trace.clone());
                engine.configure_playlist_file(state_file.to_path_buf());
                Ok(())
            }
            "pause" => engine.manual_pause_command(value_as_str("command"), wall),
            "prepare" => engine.prepare_with_clock(|| clock.get()),
            "cancel" => {
                engine.cancel(value_as_str("reason"));
                Ok(())
            }
            "seed" => {
                engine.playlist_minutes = 2;
                engine.playlist_settings = Some(Settings::default());
                engine.playlist_output = value_as_str("output").into();
                engine.rotate_at = wall;
                engine.last_error = "Previous failure".into();
                Ok(())
            }
            "drop_scene" => {
                if let Some(s) = engine.screens.get_mut(value_as_str("output")) {
                    s.scene = None;
                }
                Ok(())
            }
            "fixture" => {
                engine.backend.stall = op["stall"].as_bool().unwrap_or(false);
                engine.backend.stream_error = op["error"].as_bool().unwrap_or(false);
                engine.backend.opening_error = op["open"].as_bool().unwrap_or(false);
                engine.backend.reject_width = op["reject"].as_i64().unwrap_or(-1) as i32;
                Ok(())
            }
            _ => panic!("unexpected operation"),
        };
        snapshots.push(json!([
            result.err(),
            path_state(&engine),
            std::mem::take(&mut *trace.borrow_mut()),
            event
        ]));
    }
    json!(snapshots)
}
fn main() {
    let state_file = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .unwrap_or_else(|| "target/private-playlist.json".into()),
    );
    for (i, line) in io::stdin().lock().lines().enumerate() {
        let in_value: Value = serde_json::from_str(&line.unwrap()).unwrap();
        println!(
            "{}",
            run(&in_value, &state_file.join(format!("state-{i}.json")))
        );
    }
}
