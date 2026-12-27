// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_daemon::power::desktop::{Apps, Rect, Window};
use std::io::{self, BufRead, Write};

fn main() {
    let mut output = io::BufWriter::new(io::stdout().lock());
    let monitor = Rect {
        left: 0,
        top: 0,
        right: 8,
        bottom: 8,
    };
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let fields: Vec<i32> = line
            .split_ascii_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let (accurate, data) = fields.split_first().unwrap();
        let mut apps = Apps::default();
        let mut remaining = [[true; 8]; 7];
        for w in data.chunks_exact(10) {
            let [pid, l, t, r, b, focus, zoom, caption, shape, eligible] = *w else {
                unreachable!()
            };
            if eligible == 0 {
                continue;
            }
            let frame = Rect {
                left: l,
                top: t,
                right: r,
                bottom: b,
            };
            if apps.window(
                Window {
                    pid: pid as u32,
                    frame,
                    focused: focus != 0,
                    zoomed: zoom != 0,
                    caption: caption != 0,
                },
                monitor,
            ) {
                // Synthetic opaque regions clipped to the same Win32 frame;
                // the mock excludes one pixel column from a shaped client.
                for (y, row) in remaining.iter_mut().enumerate() {
                    for (x, pixel) in row.iter_mut().enumerate() {
                        let (x, y) = (x as i32, y as i32);
                        if l <= x && x < r && t <= y && y < b && (shape == 0 || x != l + 2) {
                            *pixel = false;
                        }
                    }
                }
            }
        }
        let s = apps.finish(*accurate != 0 && remaining.iter().flatten().all(|p| !p));
        write!(output, "{}", u8::from(s.covered)).unwrap();
        for a in s.apps {
            write!(
                output,
                " {} {} {}",
                u8::from(a.focused),
                u8::from(a.maximized),
                u8::from(a.fullscreen)
            )
            .unwrap();
        }
        writeln!(output).unwrap();
    }
}
