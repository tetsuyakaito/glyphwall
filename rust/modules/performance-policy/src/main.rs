// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_policy_recovery::{decide, parse_policy, parse_policy_input_json, policy_defaults};
use serde_json::{json, Value};
use std::io::{self, BufRead};

fn main() -> io::Result<()> {
    for line in io::stdin().lock().lines() {
        let q: Value = parse_policy_input_json(&line?).expect("valid oracle input");
        let answer = if q.get("defaults").is_some() {
            policy_defaults()
        } else {
            match parse_policy(&q["policy"]) {
                Ok(p) => json!(decide(
                    &p,
                    &serde_json::from_value(q["state"].clone()).expect("valid oracle state"),
                    q["manual"].as_bool().unwrap_or(false)
                )),
                Err(error) => json!({"error": error}),
            }
        };
        println!("{answer}");
    }
    Ok(())
}
