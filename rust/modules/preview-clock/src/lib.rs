// SPDX-License-Identifier: GPL-3.0-or-later
//! Non-I/O decisions for the original Glyphfall Qt picker preview worker.
//! All times use monotonic seconds from the preview's start, not frame counts.
pub const INVALID_SIZE: &str = "Choose an output up to 8192 px per side and 16 megapixels.";

pub fn validate_size(width: i32, height: i32) -> Result<(), &'static str> {
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) || width * height > 4096 * 4096
    {
        Err(INVALID_SIZE)
    } else {
        Ok(())
    }
}
pub fn can_seek_outgoing(source_empty: bool, previous_time: f64) -> bool {
    !source_empty && previous_time.is_finite() && previous_time >= 0.
}
pub fn accepts_outgoing(still: bool, pts: f64, frame_duration: f64, previous_time: f64) -> bool {
    still || (pts <= previous_time + 1e-8 && previous_time + 1e-8 < pts + frame_duration)
}
// std::min(a,b) chooses a if equal or unordered (important at signed zero).
fn cpp_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}
#[derive(Debug, Copy, Clone)]
pub struct PreviewClock {
    pub transition: f64,
    pub end: f64,
    pub interval: f64,
}
impl PreviewClock {
    pub fn new(effect_none: bool, duration_ms: i32, still: bool, fps: i32) -> Self {
        let transition = if effect_none {
            0.
        } else {
            f64::from(duration_ms) / 1000.
        };
        Self {
            transition,
            end: transition + if still { 0. } else { 3. },
            interval: 1. / f64::from(fps.clamp(1, 60)),
        }
    }
    pub fn note(self, previous_picture: bool) -> &'static str {
        if self.transition <= 0. {
            ""
        } else if previous_picture {
            "Approx. outgoing"
        } else {
            "Neutral background"
        }
    }
    pub fn progress(self, elapsed: f64) -> f64 {
        if self.end != 0. {
            elapsed / self.end
        } else {
            1.
        }
    }
    pub fn done(self, elapsed: f64) -> bool {
        elapsed >= self.end
    }
    pub fn next_deadline(self, elapsed: f64) -> f64 {
        cpp_min(self.end, elapsed + self.interval)
    }
    /// Called when the previous frame has been consumed. Passing actual elapsed
    /// time preserves sampling speed when the UI thread is slower than the cap.
    pub fn after_backpressure(self, actual_elapsed: f64) -> f64 {
        cpp_min(self.end, actual_elapsed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guard_bounds() {
        assert!(validate_size(4096, 4096).is_ok());
        assert!(validate_size(8192, 2048).is_ok());
        assert!(validate_size(8192, 2049).is_err());
        assert!(validate_size(i32::MAX, i32::MAX).is_err());
    }
    #[test]
    fn stalls_keep_media_clock_and_sample_the_exact_end() {
        let c = PreviewClock::new(false, 5000, false, 100);
        assert_eq!(c.end, 8.);
        assert_eq!(c.after_backpressure(7.924), 7.924);
        assert_eq!(c.after_backpressure(12.5), 8.);
        assert!(c.done(8.));
        assert_eq!(c.progress(8.), 1.);
    }
    #[test]
    fn static_without_transition_has_only_final_frame() {
        let c = PreviewClock::new(true, 5000, true, 30);
        assert_eq!(c.note(true), "");
        assert!(c.done(0.));
        assert_eq!(c.progress(0.), 1.);
    }
}
