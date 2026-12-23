//! Glyphfall settings and command option semantics. See LICENSE.
use serde_json::{json, Value};
mod grisu;
mod grisu_powers;
mod json_text;
fn cmsg(mut s: String) -> String {
    if let Some(i) = s.find('\0') {
        s.truncate(i)
    }
    s
}
use json_text::dump;
pub type Result<T> = std::result::Result<T, String>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Fall,
    Wipe,
    None,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub effect: Effect,
    pub duration_ms: i32,
    pub start_cols: i32,
    pub cols: i32,
    pub fps: i32,
    pub rtl: bool,
    pub mono: bool,
    pub contain: bool,
    pub spaces: bool,
    pub seed: u32,
    pub max_cols: i32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            effect: Effect::Fall,
            duration_ms: 5000,
            start_cols: 80,
            cols: 0,
            fps: 60,
            rtl: false,
            mono: false,
            contain: false,
            spaces: false,
            seed: 42,
            max_cols: 200,
        }
    }
}
pub fn integer(s: &str, lo: i32, hi: i32) -> Result<i32> {
    s.parse::<i32>()
        .ok()
        .filter(|v| !s.starts_with('+') && (lo..=hi).contains(v))
        .ok_or_else(|| cmsg(format!("Expected integer in {lo}..{hi}, got '{s}'")))
}
pub fn number(s: &str, lo: f64, hi: f64) -> Result<f64> {
    let result = s.parse::<f64>().ok().filter(|v| {
        !s.starts_with('+') && v.is_finite() && *v>=lo && *v<=hi &&
        // std::from_chars treats rounding to zero from a nonzero significand as underflow.
        (*v != 0.0 || !s.split(['e','E']).next().unwrap_or("").bytes().any(|b| matches!(b,b'1'..=b'9')))
    });
    result.ok_or_else(|| cmsg(format!("Invalid time '{s}'")))
}
fn parse_entry(k: &str, v: &Value, s: &mut Settings) -> Result<()> {
    let owned;
    let x = if let Some(t) = v.as_str() {
        t
    } else {
        owned = dump(v);
        &owned
    };
    let flag = || match x {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("Expected boolean for {k}")),
    };
    match k {
        "transition" => {
            s.effect = match x {
                "fall" => Effect::Fall,
                "wipe" => Effect::Wipe,
                "none" => Effect::None,
                _ => return Err("Expected fall, wipe or none".into()),
            }
        }
        "direction" => {
            s.rtl = match x {
                "right-to-left" => true,
                "left-to-right" => false,
                _ => return Err("Expected left-to-right or right-to-left".into()),
            }
        }
        "fit" => {
            s.contain = match x {
                "contain" => true,
                "cover" => false,
                _ => return Err("Expected cover or contain".into()),
            }
        }
        "duration-ms" => s.duration_ms = integer(x, 0, 60000)?,
        "start-cols" => s.start_cols = integer(x, 8, 1024)?,
        "max-cols" => s.max_cols = integer(x, 8, 1024)?,
        "cols" => s.cols = if x == "auto" { 0 } else { integer(x, 8, 1024)? },
        "fps" => s.fps = integer(x, 1, 240)?,
        "seed" => s.seed = integer(x, 0, i32::MAX)? as u32,
        "mono" => s.mono = flag()?,
        "color" => s.mono = !flag()?,
        "spaces" => s.spaces = flag()?,
        "no-spaces" => s.spaces = !flag()?,
        _ => {}
    }
    Ok(())
}
pub fn parse_settings(data: &Value, mut base: Settings) -> Result<Settings> {
    if let Some(m) = data.as_object() {
        for (k, v) in m {
            parse_entry(k, v, &mut base)?;
        }
    }
    Ok(base)
}
pub fn parse_config(data: &Value) -> Result<Settings> {
    let m = data.as_object().ok_or("Expected a JSON object")?;
    for (k, v) in m {
        if !matches!(
            k.as_str(),
            "transition"
                | "direction"
                | "duration-ms"
                | "start-cols"
                | "cols"
                | "fps"
                | "seed"
                | "fit"
                | "mono"
                | "spaces"
                | "max-cols"
        ) {
            return Err(cmsg(format!("Unknown config key {k}")));
        }
        if k == "cols" && v.as_str() == Some("auto") {
            return Err("Remove cols for Auto".into());
        }
    }
    parse_settings(data, Settings::default())
}
pub fn serialize_settings(s: &Settings) -> Value {
    let mut obj = json!({"transition":match s.effect{Effect::Fall=>"fall",Effect::Wipe=>"wipe",Effect::None=>"none"},
        "direction":if s.rtl{"right-to-left"}else{"left-to-right"}, "fit":if s.contain{"contain"}else{"cover"},
        "mono":s.mono,"spaces":s.spaces,"duration-ms":s.duration_ms,"start-cols":s.start_cols,
        "max-cols":s.max_cols,"fps":s.fps,"seed":s.seed});
    if s.cols != 0 {
        obj["cols"] = json!(s.cols)
    }
    obj
}
#[derive(Debug, Clone)]
pub struct Options {
    pub command: String,
    pub paths: Vec<String>,
    pub values: Value,
}
impl Options {
    pub fn has(&self, key: &str) -> bool {
        self.values.get(key).is_some()
    }
    pub fn get<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.values
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or(fallback)
    }
    pub fn parse(args: &[String]) -> Result<Self> {
        Self::parse_for(args, cfg!(windows))
    }
    pub fn parse_for(args: &[String], windows: bool) -> Result<Self> {
        let command = args.first().ok_or("Missing command")?.to_owned();
        let mut out = Self {
            command: command.clone(),
            paths: Vec::new(),
            values: json!({}),
        };
        let c = command.as_str();
        if windows && c == "retry" && args.len() == 1 {
            return Ok(out);
        }
        let render = matches!(
            c,
            "capture" | "set" | "playlist" | "next" | "prev" | "daemon" | "adjust"
        );
        if !render
            && !matches!(
                c,
                "status" | "rotation" | "pause" | "resume" | "stop" | "toggle"
            )
        {
            return Err(cmsg(format!("Unknown command {c}")));
        }
        let allowed = |k: &str| {
            (render
                && matches!(
                    k,
                    "transition"
                        | "duration-ms"
                        | "start-cols"
                        | "cols"
                        | "max-cols"
                        | "direction"
                        | "fps"
                        | "seed"
                        | "fit"
                        | "mono"
                        | "color"
                        | "spaces"
                        | "no-spaces"
                ))
                || match c {
                    "capture" => matches!(
                        k,
                        "from"
                            | "to"
                            | "dir"
                            | "size"
                            | "times"
                            | "seconds"
                            | "old-time"
                            | "old-cols"
                            | "old-mono"
                            | "bench"
                    ),
                    "daemon" => k == "backend" || (windows && k == "restore"),
                    "adjust" => k == "output",
                    "status" => k == "json",
                    "set" | "playlist" => matches!(k, "output" | "replay" | "interval-minutes"),
                    "next" | "prev" => matches!(k, "output" | "replay"),
                    "rotation" => k == "interval-minutes",
                    _ => false,
                }
        };
        let mut positional = false;
        let mut it = args[1..].iter();
        while let Some(part) = it.next() {
            if !positional && part == "--" {
                positional = true;
                continue;
            }
            if positional || !part.starts_with("--") {
                out.paths.push(part.clone());
                continue;
            }
            let key = &part[2..];
            if !allowed(key) || out.has(key) {
                return Err(cmsg(format!("Unknown or duplicate option --{key}")));
            }
            let val = if matches!(
                key,
                "mono"
                    | "color"
                    | "spaces"
                    | "no-spaces"
                    | "replay"
                    | "json"
                    | "bench"
                    | "old-mono"
                    | "restore"
            ) {
                "true"
            } else {
                it.next()
                    .map(String::as_str)
                    .filter(|v| !v.is_empty() && !v.starts_with("--"))
                    .ok_or_else(|| format!("Missing value for --{key}"))?
            };
            out.values[key] = json!(val);
        }
        if c == "rotation" && !out.has("interval-minutes") {
            return Err("Specify --interval-minutes N, or 0 to stop rotation".into());
        }
        if let Some(v) = out.values["interval-minutes"].as_str() {
            integer(v, 0, 525600)?;
        }
        if out.has("spaces") && out.has("no-spaces") {
            return Err("Choose either --spaces or --no-spaces".into());
        }
        if out.has("mono") && out.has("color") {
            return Err("Choose either --mono or --color".into());
        }
        if out.paths.len() != usize::from(matches!(c, "set" | "playlist")) {
            return Err(format!("Unexpected number of paths for {c}"));
        }
        parse_settings(&out.values, Settings::default())?;
        Ok(out)
    }
}

/// Reuse upstream-compatible scalar and compact JSON formatting for status output.
pub use json_text::dump as dump_json;
