// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_primary_engine::{
    Backend, Decision, Display, Effect, Engine, Output, Settings, Size,
};
use glyphwall_settings as cfg;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead},
    path::Path,
};
fn to_engine(s: cfg::Settings) -> Settings {
    Settings {
        effect: match s.effect {
            cfg::Effect::Fall => Effect::Fall,
            cfg::Effect::Wipe => Effect::Wipe,
            cfg::Effect::None => Effect::None,
        },
        fps: s.fps as f64,
        duration_ms: s.duration_ms,
        start_cols: s.start_cols,
        cols: s.cols,
        max_cols: s.max_cols,
        rtl: s.rtl,
        mono: s.mono,
        contain: s.contain,
        spaces: s.spaces,
        seed: s.seed,
    }
}
fn config(s: Settings) -> Value {
    cfg::serialize_settings(&cfg::Settings {
        effect: match s.effect {
            Effect::Fall => cfg::Effect::Fall,
            Effect::Wipe => cfg::Effect::Wipe,
            Effect::None => cfg::Effect::None,
        },
        fps: s.fps as i32,
        duration_ms: s.duration_ms,
        start_cols: s.start_cols,
        cols: s.cols,
        max_cols: s.max_cols,
        rtl: s.rtl,
        mono: s.mono,
        contain: s.contain,
        spaces: s.spaces,
        seed: s.seed,
    })
}
#[derive(Default)]
struct Mock {
    draw: Option<Settings>,
    prepare: u32,
    fail: bool,
}
impl Backend for Mock {
    type Stream = ();
    type Frame = ();
    type Scene = ();
    fn open(&mut self, _: &Path, _: f64) -> Result<(), String> {
        Ok(())
    }
    fn frame(&mut self, _: &mut (), _: f64) -> Result<Option<()>, String> {
        Ok(Some(()))
    }
    fn pts(&self, _: &()) -> f64 {
        2.
    }
    fn same(&self, _: &(), _: &()) -> bool {
        true
    }
    fn still(&self, _: &()) -> bool {
        false
    }
    fn fps(&self, _: &()) -> f64 {
        30.
    }
    fn scene(&mut self, _: Size, _: &(), _: Settings) -> Result<(), String> {
        Ok(())
    }
    fn handoff(&mut self, _: &mut (), _: &(), s: Settings) -> Result<(), String> {
        self.prepare += 1;
        if self.fail {
            return Err("prepare rejected".into());
        }
        self.draw = Some(s);
        Ok(())
    }
    fn stage(&self, _: &()) -> f64 {
        3.
    }
    fn phase(&self, _: &()) -> &str {
        "still"
    }
    fn draw(&mut self, _: &mut (), _: &(), _: f64) -> Result<(), String> {
        Ok(())
    }
}
struct Sink;
impl Display<()> for Sink {
    fn output(&mut self) -> Output {
        Output {
            size: (1000, 900),
            ready: true,
            generation: 1,
        }
    }
    fn begin(&mut self) {}
    fn submit(&mut self, _: &(), _: Size) -> Result<(), String> {
        Ok(())
    }
    fn present(&mut self) -> f64 {
        0.
    }
    fn idle(&mut self) {}
    fn hide(&mut self) {}
    fn retry(&mut self) {}
}
fn go(q: Value) -> Value {
    let b = |key: &str| q[key].as_bool().unwrap();
    let mut runtime = Engine::new(Mock::default(), Sink);
    let old = cfg::parse_config(&q["old"]).unwrap();
    let output = q["output"].as_str().unwrap();
    let decision = |paused, unload| Decision {
        paused,
        unload,
        fps_cap: 0,
        reason: String::new(),
    };
    if b("active") {
        runtime.set(Path::new("a"), to_engine(old)).unwrap();
        runtime.tick(|| 1, &decision(b("paused"), false)).unwrap();
        if !b("scene") {
            runtime.tick(|| 2, &decision(true, true)).unwrap();
        }
    }
    if b("pending") {
        runtime.set(Path::new("b"), to_engine(old)).unwrap();
    }
    runtime.backend.prepare = 0;
    runtime.backend.fail = b("fail");
    let result = if b("pending") {
        Err("Wallpaper switch pending. Wait for it to finish and edit again.".into())
    } else if !output.is_empty() && output != "Primary display" {
        Err(format!("Output no longer available: {output}"))
    } else if !b("active") {
        Err("No active wallpaper on the selected output.".into())
    } else {
        cfg::parse_settings(&q["patch"], old).and_then(|s| runtime.adjust(to_engine(s), &mut || 9))
    };
    json!({"current":runtime.current_settings().map(config),"draw":runtime.backend.draw.map(config),
        "prepare":runtime.backend.prepare,"error":result.err().unwrap_or_default()})
}
fn main() {
    for jsonl in io::stdin().lock().lines() {
        let input = serde_json::from_str(&jsonl.unwrap()).unwrap();
        println!("{}", go(input));
    }
}
