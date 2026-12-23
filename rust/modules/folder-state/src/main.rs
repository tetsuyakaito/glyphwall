// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_folder_state::{qt_absolute_linux, select, FolderState};
use serde_json::{json, Value};
use std::io::{self, BufRead};
fn folder(v: &Value) -> FolderState {
    FolderState {
        directory: v["directory"].as_str().unwrap_or("").into(),
        selected: v["selected"].as_str().unwrap_or("").into(),
    }
}
fn main() -> io::Result<()> {
    for line in io::stdin().lock().lines() {
        let q: Value = serde_json::from_str(&line?).unwrap();
        let result = match q["op"].as_str().unwrap() {
            "load" => json!(FolderState::decode(
                q["bytes"].as_str().unwrap().as_bytes(),
                qt_absolute_linux
            )),
            "save" => json!(String::from_utf8(folder(&q["state"]).encode()).unwrap()),
            "select" => json!(select(
                q["restore"].as_bool().unwrap(),
                q["current"].as_str().unwrap(),
                q["count"].as_i64().unwrap() as i32,
                folder(&q["playing"]),
                || folder(&q["recent"]),
                || folder(&q["saved"]),
                |p| q["available"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|x| x.as_str() == Some(p))
            )),
            _ => unreachable!(),
        };
        println!("{result}");
    }
    Ok(())
}
