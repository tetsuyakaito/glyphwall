// SPDX-License-Identifier: GPL-3.0-or-later
//! Unified entry for the recovered Windows capture, daemon, and pipe client.
use glyphwall_cli::{control_arguments, entry, CliError, Output, Platform, Route};
use glyphwall_settings::{dump_json, Options};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const VERSION: &str = "1.0.3";
pub const CONTROL_TIMEOUT_MS: u32 = 30_000;

/// Capture/daemon/client backends may all be replaced with pure fixtures.
pub fn dispatch(
    argv: &[String],
    root: impl FnOnce() -> Result<PathBuf, CliError>,
    capture: impl FnOnce(&Options, &Path) -> Result<Output, CliError>,
    daemon: impl FnOnce(&Options, &Path) -> Result<Output, CliError>,
    client: impl FnOnce(&Options) -> Result<Output, CliError>,
) -> Output {
    entry(
        argv,
        Platform::Windows,
        VERSION,
        |args| Options::parse_for(args, true),
        root,
        |route, options, root| match route {
            Route::Capture => capture(&options, &root),
            Route::Daemon if !matches!(options.get("backend", "auto"), "auto" | "windows") => {
                Err(CliError::Invalid("Expected backend auto or windows".into()))
            }
            Route::Daemon => daemon(&options, &root),
            Route::Client => client(&options),
        },
    )
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
        Value::String(_) => "string",
    }
}

fn type_error(v: &Value) -> CliError {
    CliError::Runtime(format!(
        "[json.exception.type_error.302] type must be string, but is {}",
        kind(v)
    ))
}

fn json_text(v: &Value, compact: bool, depth: usize, buf: &mut String) {
    let line = |buf: &mut String, indent| {
        if !compact {
            buf.push('\n');
            buf.extend(std::iter::repeat_n(' ', indent * 2));
        }
    };
    match v {
        Value::Array(a) if !a.is_empty() => {
            buf.push('[');
            for (i, v) in a.iter().enumerate() {
                if i != 0 {
                    buf.push(',');
                }
                line(buf, depth + 1);
                json_text(v, compact, depth + 1, buf);
            }
            line(buf, depth);
            buf.push(']');
        }
        Value::Object(m) if !m.is_empty() => {
            // nlohmann's map order is lexical, independent of other crates'
            // serde_json feature selection.
            let mut fields = m.iter().collect::<Vec<_>>();
            fields.sort_unstable_by(|a, b| a.0.cmp(b.0));
            buf.push('{');
            for (i, (key, value)) in fields.into_iter().enumerate() {
                if i != 0 {
                    buf.push(',');
                }
                line(buf, depth + 1);
                buf.push_str(&serde_json::to_string(key).expect("JSON string"));
                buf.push(':');
                if !compact {
                    buf.push(' ');
                }
                json_text(value, compact, depth + 1, buf);
            }
            line(buf, depth);
            buf.push('}');
        }
        _ => buf.push_str(&dump_json(v)),
    }
}

/// Windows client forms controlArguments before opening its pipe. The native
/// request callback verifies endpoint session, SID and message mode as before.
pub fn client_with(
    opts: &Options,
    absolute: impl Fn(&str) -> Result<String, CliError>,
    request: impl FnOnce(&[String], u32) -> Result<Value, CliError>,
) -> Result<Output, CliError> {
    let fields = opts
        .values
        .as_object()
        .ok_or_else(|| CliError::Invalid("Expected parsed options object".into()))?;
    let fields = fields
        .iter()
        .map(|(key, value)| {
            Ok((
                key.as_str(),
                value.as_str().ok_or_else(|| type_error(value))?,
            ))
        })
        .collect::<Result<Vec<_>, CliError>>()?;
    let args = control_arguments(&opts.command, fields, &opts.paths, absolute)?;
    let result = request(&args, CONTROL_TIMEOUT_MS)?;
    if let Some(error) = result.get("error") {
        return Err(match error {
            Value::String(s) => CliError::Runtime(s.split('\0').next().unwrap_or("").to_owned()),
            v => type_error(v),
        });
    }
    let mut buf = String::new();
    if opts.command == "status" {
        json_text(&result, opts.has("json"), 0, &mut buf);
        buf.push('\n');
    }
    Ok(Output::ok(buf))
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub fn run(argv: &[String]) -> Output {
    dispatch(
        argv,
        || glyphwall_cli::resources::resource_root(Path::new("")),
        glyphwall_capture_native::capture,
        |opts, root| {
            glyphfall_windows_daemon::windows::run_options(opts, root.to_owned())
                .map(|()| Output::ok(""))
                .map_err(CliError::Runtime)
        },
        |opts| {
            client_with(opts, glyphwall_cli::absolute_utf8, |args, ms| {
                glyphfall_wire::win_client::request(args, ms)
                    .map_err(|e| CliError::Runtime(e.to_string()))
            })
        },
    )
}
