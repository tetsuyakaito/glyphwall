// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_daemon::state::{History, PlaylistRecord, SessionRecord};
use glyphwall_settings::parse_config;
use serde_json::{json, Value};
use std::io::{self, BufRead};
fn main() {
    for line in io::stdin().lock().lines() {
        let x: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let files = x["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let session = if x["active"].as_bool().unwrap() {
            Some(
                SessionRecord {
                    source: x["source"].as_str().unwrap().into(),
                    settings: parse_config(&x["settings"]).unwrap(),
                    manual: x["manual"].as_bool().unwrap(),
                    playlist: x["playlist"].as_bool().unwrap(),
                    minutes: x["minutes"].as_i64().unwrap() as i32,
                    history: History {
                        files: files.clone(),
                        position: x["position"].as_u64().unwrap() as usize,
                        order: x["history"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|v| v.as_u64().unwrap() as usize)
                            .collect(),
                    },
                }
                .encode(),
            )
        } else {
            None
        };
        let directory = x["directory"].as_str().unwrap();
        let playlist = files
            .get(x["index"].as_u64().unwrap() as usize)
            .map(|name| {
                PlaylistRecord {
                    directory: directory.into(),
                    selected: format!("{directory}/{name}"),
                }
                .encode()
            });
        println!("{}", json!({"session":session,"playlist":playlist}));
    }
}
