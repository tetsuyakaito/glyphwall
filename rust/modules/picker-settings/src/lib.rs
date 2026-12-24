// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure Controller settings operations. Qt owns all QVariant conversion and QML.
use glyphwall_settings::{parse_config, serialize_settings, Settings};
use serde_json::{json, Value};
use std::{collections::BTreeSet, panic::catch_unwind, slice};

/// The public QML model always includes cols, even when config omits Auto.
pub fn fields(settings: &Settings) -> Value {
    let mut map = serialize_settings(settings);
    map["cols"] = json!(settings.cols);
    map
}

/// text and flag originate from QVariant::toString() and QVariant::toBool().
pub fn edit(settings: &Settings, key: &str, text: &str, flag: bool) -> Result<Settings, String> {
    let mut config = serialize_settings(settings);
    match key {
        "cols" if text == "0" => {
            config.as_object_mut().unwrap().remove("cols");
        }
        "mono" | "spaces" => config[key] = flag.into(),
        _ => config[key] = text.into(),
    }
    parse_config(&config)
}

pub fn args_with_settings(
    mut args: Vec<String>,
    output: &str,
    s: &Settings,
    supports_max: bool,
    only: Option<&BTreeSet<String>>,
) -> Vec<String> {
    let mut fields = serialize_settings(s);
    let fields = fields.as_object_mut().unwrap();
    if !supports_max {
        fields.remove("max-cols");
    }
    let include = |key: &str| only.is_none_or(|keys| keys.contains(key));
    if !output.is_empty() {
        args.extend(["--output".into(), output.into()]);
    }
    if s.cols == 0 && include("cols") {
        args.extend(["--cols".into(), "auto".into()]);
    }
    for (key, value) in fields {
        if !include(key) {
            continue;
        }
        match key.as_str() {
            "mono" => args.push(if s.mono { "--mono" } else { "--color" }.into()),
            "spaces" => args.push(if s.spaces { "--spaces" } else { "--no-spaces" }.into()),
            _ => {
                args.push(format!("--{key}"));
                args.push(
                    value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string()),
                );
            }
        }
    }
    args
}

fn dispatch(cmd: &Value) -> Result<Value, String> {
    let s = parse_config(&cmd["config"])?;
    let st = |key: &str| {
        cmd[key]
            .as_str()
            .ok_or_else(|| format!("Expected {key} string"))
    };
    let b = |key: &str| {
        cmd[key]
            .as_bool()
            .ok_or_else(|| format!("Expected {key} boolean"))
    };
    match st("op")? {
        "fields" => Ok(json!({"fields": fields(&s)})),
        "edit" => {
            let result = edit(&s, st("key")?, st("text")?, b("flag")?)?;
            Ok(
                json!({"changed":s!=result, "config":serialize_settings(&result), "fields": fields(&result)}),
            )
        }
        "args" => {
            let only = if cmd["only"].is_null() {
                None
            } else {
                Some(serde_json::from_value(cmd["only"].clone()).map_err(|e| e.to_string())?)
            };
            let args = serde_json::from_value(cmd["args"].clone()).map_err(|e| e.to_string())?;
            Ok(
                json!({"args": args_with_settings(args, st("output")?, &s, b("supportsMax")?, only.as_ref())}),
            )
        }
        _ => Err("Unknown picker settings operation".into()),
    }
}

/// JSON exchange for C++/Qt. A non-null response is owned by Rust; release
/// it exactly once with gf_picker_settings_free and the original returned len.
///
/// # Safety
/// Respects the standard slice validity rules for input and out_len must be
/// writable. Inputs and out_len must not overlap. Neither pointer is retained.
#[no_mangle]
pub unsafe extern "C" fn gf_picker_settings_request(
    input: *const u8,
    len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    if out_len.is_null() {
        return std::ptr::null_mut();
    }
    *out_len = 0;
    if input.is_null() || len > isize::MAX as usize {
        return std::ptr::null_mut();
    }
    let Ok(response) = catch_unwind(|| {
        let request = serde_json::from_slice::<Value>(slice::from_raw_parts(input, len))
            .map_err(|e| e.to_string());
        let result = match request.and_then(|v| dispatch(&v)) {
            Ok(v) => v,
            Err(error) => json!({"error": error}),
        };
        result.to_string().into_bytes().into_boxed_slice()
    }) else {
        return std::ptr::null_mut();
    };
    *out_len = response.len();
    Box::into_raw(response).cast::<u8>()
}

/// # Safety
/// ptr and len must be one matching, owned response returned by request.
/// A null pointer is accepted as a no-op.
#[no_mangle]
pub unsafe extern "C" fn gf_picker_settings_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
    }
}
