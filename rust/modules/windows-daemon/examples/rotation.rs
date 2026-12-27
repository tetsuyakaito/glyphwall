// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_daemon::rotation::Rotation;
use std::io::{self, BufRead};
fn main() {
    let mut rotation = Rotation::default();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut p = line.split_whitespace();
        macro_rules! v {
            () => {
                p.next().unwrap().parse().unwrap()
            };
        }
        let op: u8 = v!();
        let minutes = v!();
        let now = v!();
        let count = v!();
        let delta = v!();
        let bound = v!();
        let clear = match op {
            0 => {
                rotation.arm(minutes, now);
                true
            }
            1 => rotation.broken(count, minutes, now),
            2 => {
                rotation.shift(delta);
                false
            }
            _ => false,
        };
        println!(
            "{} {} {} {}",
            rotation.due(),
            rotation.failures(),
            u8::from(clear),
            rotation.limit_delay(now, bound)
        );
    }
}
