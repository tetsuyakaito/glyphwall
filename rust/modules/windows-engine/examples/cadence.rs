// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_primary_engine::{frame_plan, next_delay, Effect, FrameInput};
use std::io::{self, BufRead};
fn main() {
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut p = line.split_whitespace();
        macro_rules! v {
            () => {
                p.next().unwrap().parse().unwrap()
            };
        }
        let dirty = v!();
        let done = v!();
        let effect = if v!() { Effect::Fall } else { Effect::None };
        let clock = v!();
        let plan = frame_plan(FrameInput {
            dirty,
            done,
            effect,
            clock,
            play_origin: v!(),
            transition_origin: v!(),
            due: v!(),
            settings_fps: v!(),
            policy_fps: v!(),
            stream_fps: v!(),
        });
        let upper = v!();
        let after_submit = v!();
        println!(
            "{} {} {} {} {} {}",
            plan.elapsed.to_bits(),
            plan.animation.to_bits(),
            plan.period.to_bits(),
            plan.skipped,
            plan.due,
            next_delay(after_submit, plan.due, upper)
        );
    }
}
