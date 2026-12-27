// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_policy_recovery::parse_policy;
use glyphfall_windows_daemon::power::{Monitor, Signals, Update, SESSION_DISPLAY_GUID};
use serde_json::json;
use std::io::{self, BufRead};
fn main() {
    let mut monitor = Monitor::default();
    let mut s = Signals::default();
    let (mut polls, mut loads) = (0, 0);
    for row in io::stdin().lock().lines() {
        let row = row.unwrap();
        let mut p = row.split_whitespace();
        macro_rules! v {
            () => {
                p.next().unwrap().parse().unwrap()
            };
        }
        let now = v!();
        let manual: u8 = v!();
        let event: u8 = v!();
        let what: u32 = v!();
        let data: u8 = v!();
        let screen: u32 = v!();
        let sample: u8 = v!();
        let ac: u8 = v!();
        let saving: u8 = v!();
        let profile: u8 = v!();
        let battery: u8 = v!();
        let saver: u8 = v!();
        let cap: u8 = v!();
        if event == 1 {
            s.session(what);
        } else if event == 2 {
            let mut b = [0u8; 24];
            b[..16].copy_from_slice(&SESSION_DISPLAY_GUID);
            b[16] = 4;
            if data == 2 {
                b[0] ^= 1;
            }
            if data == 3 {
                b[16] = 3;
            }
            b[20..].copy_from_slice(&screen.to_le_bytes());
            s.power(what, (data != 0).then_some(&b));
        }
        let d = monitor.evaluate(
            now,
            manual != 0,
            s,
            || {
                polls += 1;
                (sample != 0).then_some((ac, saving))
            },
            || {
                loads += 1;
                match profile {
                    1 => Update::Default,
                    2 => Update::Replace(
                        parse_policy(&json!({
                "battery":battery,"saver":saver,"batteryFps":cap}))
                        .unwrap(),
                    ),
                    _ => Update::Keep,
                }
            },
        );
        println!(
            "{}",
            json!({"paused":d.paused,"unload":d.unload,"cap":d.fps_cap,"reason":d.reason,
            "locked":s.locked,"display":s.display_off,"suspended":s.suspended,"polls":polls,"loads":loads})
        );
    }
}
