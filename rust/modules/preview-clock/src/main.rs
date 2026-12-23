// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_preview_clock::*;
use std::io::{self, BufRead};
fn main() {
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let a: Vec<_> = line.split_whitespace().collect();
        let i = |n: usize| a[n].parse::<i32>().unwrap();
        let f = |n: usize| f64::from_bits(u64::from_str_radix(a[n], 16).unwrap());
        let c = PreviewClock::new(i(2) != 0, i(3), i(4) != 0, i(5));
        let note = match c.note(i(6) != 0) {
            "Approx. outgoing" => 1,
            "Neutral background" => 2,
            "" => 0,
            _ => unreachable!(),
        };
        println!(
            "{} {} {} {} {} {:016x} {:016x} {:016x} {:016x} {:016x} {:016x}",
            validate_size(i(0), i(1)).is_ok() as u8,
            can_seek_outgoing(i(7) != 0, f(8)) as u8,
            accepts_outgoing(i(4) != 0, f(9), f(10), f(8)) as u8,
            c.done(f(11)) as u8,
            note,
            c.transition.to_bits(),
            c.end.to_bits(),
            c.interval.to_bits(),
            c.progress(f(11)).to_bits(),
            c.next_deadline(f(11)).to_bits(),
            c.after_backpressure(f(12)).to_bits()
        );
    }
}
