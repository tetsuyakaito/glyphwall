// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of the platform-independent performance policy in control/policy.cpp.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Action {
    Run,
    Pause,
    Stop,
}
impl Action {
    fn parse(v: &Value) -> Result<Self, String> {
        Ok([Self::Run, Self::Pause, Self::Stop][bounded(v, 2)? as usize])
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Condition {
    Running,
    Focused,
    Maximized,
    Fullscreen,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppRule {
    pub path: String,
    pub filename_only: bool,
    pub enabled: bool,
    pub when: Condition,
    pub action: Action,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Policy {
    pub focused: Action,
    pub maximized: Action,
    pub fullscreen: Action,
    pub covered: Action,
    pub battery: Action,
    pub saver: Action,
    pub battery_fps: u32,
    pub rules: Vec<AppRule>,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            focused: Action::Run,
            maximized: Action::Pause,
            fullscreen: Action::Pause,
            covered: Action::Pause,
            battery: Action::Pause,
            saver: Action::Pause,
            battery_fps: 0,
            rules: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Application {
    pub path: String,
    pub filename: String,
    pub focused: bool,
    pub maximized: bool,
    pub fullscreen: bool,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Conditions {
    pub locked: bool,
    pub display_off: bool,
    pub suspended: bool,
    pub battery: bool,
    pub saver: bool,
    pub covered: bool,
    pub apps: Vec<Application>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub paused: bool,
    pub unload: bool,
    pub fps_cap: u32,
    pub reason: String,
}
pub fn policy_defaults() -> Value {
    let p = Policy::default();
    json!({"focused": p.focused as u8, "maximized": p.maximized as u8,
        "fullscreen": p.fullscreen as u8, "covered": p.covered as u8,
        "battery": p.battery as u8, "saver": p.saver as u8,
        "batteryFps": p.battery_fps, "rules": []})
}
fn bounded(v: &Value, max: u32) -> Result<u32, String> {
    v.as_u64()
        .or_else(|| v.as_i64().and_then(|x| u64::try_from(x).ok()))
        .filter(|x| *x <= u64::from(max))
        .map(|x| x as u32)
        .ok_or_else(|| "Invalid performance preference".into())
}
fn kind(v: &Value) -> &'static str {
    if v.is_null() {
        "null"
    } else if v.is_boolean() {
        "boolean"
    } else if v.is_number() {
        "number"
    } else if v.is_string() {
        "string"
    } else if v.is_array() {
        "array"
    } else {
        "object"
    }
}
fn entry<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    if !v.is_object() {
        return Err(format!(
            "[json.exception.type_error.304] cannot use at() with {}",
            kind(v)
        ));
    }
    v.get(key)
        .ok_or_else(|| format!("[json.exception.out_of_range.403] key '{key}' not found"))
}
fn wrong_type(v: &Value, expected: &str) -> String {
    format!(
        "[json.exception.type_error.302] type must be {expected}, but is {}",
        kind(v)
    )
}
/// Preserve the reference distinction between integer -0 and floating -0.0.
pub fn parse_policy_input_json(input: &str) -> Result<Value, serde_json::Error> {
    serde_json::from_str(input)
}

pub fn parse_policy_json(input: &str) -> Result<Policy, String> {
    let value = parse_policy_input_json(input).map_err(|e| e.to_string())?;
    parse_policy(&value)
}

pub fn parse_policy(data: &Value) -> Result<Policy, String> {
    let defaults = policy_defaults();
    if !data.is_object() {
        return Err(format!(
            "[json.exception.type_error.312] cannot use update() with {}",
            kind(data)
        ));
    }
    let val = |key: &str| data.get(key).unwrap_or(&defaults[key]);
    let mut p = Policy {
        focused: Action::parse(val("focused"))?,
        maximized: Action::parse(val("maximized"))?,
        fullscreen: Action::parse(val("fullscreen"))?,
        covered: Action::parse(val("covered"))?,
        battery: Action::parse(val("battery"))?,
        saver: Action::parse(val("saver"))?,
        battery_fps: bounded(val("batteryFps"), 240)?,
        rules: Vec::new(),
    };
    let rules = val("rules")
        .as_array()
        .filter(|r| r.len() <= 128)
        .ok_or_else(|| "Expected up to 128 application rules".to_string())?;
    for rule in rules {
        let path = entry(rule, "path")?;
        let path = path.as_str().ok_or_else(|| wrong_type(path, "string"))?;
        if path.is_empty() || path.len() > 32768 || path.contains('\0') {
            return Err("Invalid application path".into());
        }
        let boolean = |key| {
            let v = entry(rule, key)?;
            v.as_bool().ok_or_else(|| wrong_type(v, "boolean"))
        };
        p.rules.push(AppRule {
            path: path.to_owned(),
            filename_only: boolean("filenameOnly")?,
            enabled: boolean("enabled")?,
            when: [
                Condition::Running,
                Condition::Focused,
                Condition::Maximized,
                Condition::Fullscreen,
            ][bounded(entry(rule, "when")?, 3)? as usize],
            action: Action::parse(entry(rule, "action")?)?,
        });
    }
    Ok(p)
}
pub fn decide(policy: &Policy, state: &Conditions, manual_pause: bool) -> Decision {
    let mut action = Action::Run;
    let mut reason = String::new();
    let mut apply = |candidate, label: &str| {
        if candidate > action || reason.is_empty() {
            action = candidate;
            reason = label.to_owned();
        }
    };
    if manual_pause {
        apply(Action::Pause, "Manual pause");
    }
    if state.locked {
        apply(Action::Pause, "Workstation locked");
    }
    if state.suspended {
        apply(Action::Pause, "System suspended");
    }
    if state.display_off {
        apply(Action::Pause, "Display off");
    }
    if state.saver {
        apply(policy.saver, "Battery saver");
    }
    if state.battery {
        apply(policy.battery, "On battery");
    }
    let first = policy.rules.iter().find(|r| {
        r.enabled
            && state.apps.iter().any(|a| {
                (if r.filename_only {
                    &a.filename
                } else {
                    &a.path
                }) == &r.path
                    && match r.when {
                        Condition::Running => true,
                        Condition::Focused => a.focused,
                        Condition::Maximized => a.maximized,
                        Condition::Fullscreen => a.fullscreen,
                    }
            })
    });
    if let Some(rule) = first {
        let leaf = rule.path.rsplit(['/', '\\']).next().unwrap_or("");
        apply(rule.action, &format!("Rule for {leaf}"));
    } else {
        for app in &state.apps {
            if app.fullscreen {
                apply(policy.fullscreen, "Fullscreen app");
            }
            if app.maximized {
                apply(policy.maximized, "Maximized app");
            }
            if app.focused {
                apply(policy.focused, "Focused app");
            }
        }
        if state.covered {
            apply(policy.covered, "Desktop covered");
        }
    }
    let reason = match action {
        Action::Stop => format!("Stopped · {reason}"),
        Action::Pause => format!("Paused · {reason}"),
        Action::Run if !reason.is_empty() => format!("Running · {reason}"),
        Action::Run => reason,
    };
    Decision {
        paused: action != Action::Run,
        unload: action == Action::Stop,
        fps_cap: if state.battery { policy.battery_fps } else { 0 },
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_policy_input_json, parse_policy_json};

    #[test]
    fn integral_negative_zero_is_not_float_negative_zero() {
        assert_eq!(
            parse_policy_json(r#"{"batteryFps":-0}"#)
                .unwrap()
                .battery_fps,
            0
        );
        assert!(parse_policy_json(r#"{"batteryFps":-0.0}"#).is_err());
        assert!(parse_policy_json(r#"{"batteryFps":-0e0}"#).is_err());
        assert!(parse_policy_input_json(r#"{"batteryFps":-01}"#).is_err());
        assert_eq!(
            parse_policy_input_json(r#"["引\"-0", -0]"#).unwrap()[0],
            "引\"-0"
        );
    }
}
