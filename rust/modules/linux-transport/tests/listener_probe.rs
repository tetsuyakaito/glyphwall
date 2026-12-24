// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_linux_transport::{Accepted, Listener};
use std::io::{self, Write};
extern "C" {
    fn listener_mock(scenario: i32, count: i32);
    fn listener_report();
    fn listener_replace();
}
fn outcome(mode: i32, count: i32) -> Result<&'static str, String> {
    let listener = Listener::open()?;
    if mode == 20 {
        unsafe {
            listener_replace();
        }
    }
    if !(10..=15).contains(&mode) && mode != 18 {
        return Ok("ok");
    }
    match listener.accept_one() {
        Accepted::Empty => Ok("empty-or-rejected"),
        Accepted::Packet { peer, bytes } => {
            let original = br#"{"version":1,"args":["stop"]}"#;
            assert!(
                bytes.starts_with(original) && bytes[original.len()..].iter().all(|&c| c == b' ')
            );
            assert_eq!(
                bytes.len(),
                if count == 0 {
                    original.len()
                } else {
                    count as usize
                }
            );
            peer.reply(br#"{"ack":true}"#);
            Ok("stop")
        }
        Accepted::Error { peer, message } => {
            assert!(message.bytes().all(|c| c != b'"' && c != b'\\' && c >= 32));
            peer.reply(format!(r#"{{"error":"{message}"}}"#).as_bytes());
            Ok("empty-or-rejected")
        }
    }
}
fn main() {
    let mut args = std::env::args().skip(1);
    let mode: i32 = args.next().unwrap().parse().unwrap();
    let count: i32 = args.next().unwrap().parse().unwrap();
    if mode >= 0 {
        unsafe { listener_mock(mode, count) };
    }
    print!(
        "{}",
        outcome(mode, count)
            .map(str::to_owned)
            .unwrap_or_else(|e| format!("ERR:{e}"))
    );
    io::stdout().flush().unwrap();
    if mode >= 0 {
        unsafe {
            listener_report();
        }
    }
    println!();
}
