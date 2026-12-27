// SPDX-License-Identifier: GPL-3.0-or-later
//! Pinned daemon rotation deadline and bounded broken-source retry.
use crate::Stamp;
const SECOND: Stamp = 1_000_000_000;
const MINUTE: Stamp = 60 * SECOND;

#[derive(Debug, Default)]
pub struct Rotation {
    due: Stamp,
    failed: usize,
}
impl Rotation {
    pub fn due(&self) -> Stamp {
        self.due
    }
    pub fn failures(&self) -> usize {
        self.failed
    }
    pub fn arm(&mut self, minutes: i32, now: Stamp) {
        self.failed = 0;
        self.due = if minutes != 0 {
            now.saturating_add(i64::from(minutes) * MINUTE)
        } else {
            0
        };
    }
    /// Returns true after rearming normal rotation, so the retry deck is dropped.
    pub fn broken(&mut self, count: usize, minutes: i32, now: Stamp) -> bool {
        self.failed = self.failed.wrapping_add(1);
        if self.failed >= count.wrapping_sub(1) {
            self.arm(minutes, now);
            true
        } else {
            self.due = now.saturating_add(SECOND);
            false
        }
    }
    pub fn shift(&mut self, delta: Stamp) {
        if self.due != 0 {
            self.due = self.due.saturating_add(delta);
        }
    }
    pub fn limit_delay(&self, now: Stamp, upper: i32) -> i32 {
        let waiting = ((self.due.saturating_sub(now) as f64 / 1_000_000_000.) * 1000.)
            .ceil()
            .clamp(0., 1000.) as i32;
        upper.min(waiting)
    }
}
