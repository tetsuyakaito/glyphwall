// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_wire::win_listener_policy::{self, Incoming};
use std::io::{self, BufRead};

struct Mock {
    start: u32,
    wait_signaled: u32,
    finish_ok: bool,
    trace: String,
}
impl Incoming for Mock {
    fn start(&mut self) -> Result<(), u32> {
        self.trace.push('S');
        if self.start == 0 {
            Ok(())
        } else {
            Err(self.start)
        }
    }
    fn wait_for_connect(&mut self) -> bool {
        self.trace.push('W');
        self.wait_signaled == 1
    }
    fn cancel(&mut self) {
        self.trace.push('C');
    }
    fn finish(&mut self, blocking: bool) -> bool {
        self.trace.push(if blocking { 'D' } else { 'F' });
        self.finish_ok
    }
}
fn main() {
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let mut v = line.split_ascii_whitespace().map(|x| x.parse().unwrap());
        let mut mock = Mock {
            start: v.next().unwrap(),
            wait_signaled: v.next().unwrap(),
            finish_ok: v.next().unwrap() != 0,
            trace: String::new(),
        };
        println!(
            "{} {}",
            win_listener_policy::connect(&mut mock) as u8,
            mock.trace
        );
    }
}
