// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_wire::win_policy::{transfer, Direction, Transfer};
use serde_json::{json, Value};
use std::io::{self, BufRead};

struct Mock<'a> {
    row: &'a Value,
    trace: Vec<&'static str>,
}
impl Mock<'_> {
    fn result(&self, key: &str) -> Result<u32, u32> {
        let v = &self.row[key];
        let n = v[1].as_u64().unwrap() as u32;
        if v[0].as_bool().unwrap() {
            Ok(n)
        } else {
            Err(n)
        }
    }
}
impl Transfer for Mock<'_> {
    fn begin(&mut self) -> Result<u32, u32> {
        self.trace.push(if self.row["write"] == true {
            "write"
        } else {
            "read"
        });
        self.result("begin")
    }
    fn wait(&mut self) -> bool {
        self.trace.push("wait");
        self.row["wait"] == true
    }
    fn cancel(&mut self) {
        self.trace.push("cancel");
    }
    fn complete(&mut self, blocking: bool) -> Result<u32, u32> {
        self.trace.push(if blocking { "drain" } else { "complete" });
        self.result("complete")
    }
}
fn main() {
    for row in io::stdin()
        .lock()
        .lines()
        .map_while(Result::ok)
        .map(|line| serde_json::from_str::<Value>(&line).unwrap())
    {
        let mut mock = Mock {
            row: &row,
            trace: vec![],
        };
        let d = if row["write"] == true {
            Direction::Write
        } else {
            Direction::Read
        };
        let count = row["len"].as_u64().unwrap() as u32;
        let out = match transfer(&mut mock, d, count) {
            Ok(n) => json!({"count":n,"trace":mock.trace}),
            Err(e) => json!({"action":e.action,"code":e.code,"trace":mock.trace}),
        };
        println!("{out}");
    }
}
