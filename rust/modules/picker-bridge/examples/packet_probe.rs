// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_picker_bridge::{request_packet, timeout_ms};
use serde_json::json;
use std::io::{self, BufRead};
fn main() {
    for line in io::stdin().lock().lines() {
        let args: Vec<String> = serde_json::from_str(&line.unwrap()).unwrap();
        let out = match request_packet(&args) {
            Ok(p) => json!({"packet":String::from_utf8(p).unwrap()}),
            Err(e) => json!({"error":e}),
        };
        println!("{}", json!({"timeout_ms":timeout_ms(&args),"result":out}));
    }
}
