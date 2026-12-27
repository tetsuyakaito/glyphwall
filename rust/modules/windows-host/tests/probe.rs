// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_win_shell::*;
use std::io::{self, Read};
#[derive(Default, Clone)]
struct N {
    pid: u32,
    parent: usize,
    next: usize,
    class: usize,
    layered: bool,
    visible: bool,
    known: bool,
    late: bool,
    rect: Rect,
}
struct Graph {
    n: Vec<N>,
    pid: u32,
    shell: usize,
    p: usize,
    top: usize,
    split: [bool; 2],
    flip: u32,
    calls: usize,
}
impl Graph {
    fn get(&self, w: usize) -> &N {
        self.n
            .get(w)
            .filter(|n| !n.late || self.calls == 2)
            .unwrap_or(&self.n[0])
    }
}
impl Windows for Graph {
    fn shell(&self) -> usize {
        self.shell
    }
    fn progman(&self) -> usize {
        self.p
    }
    fn process(&self) -> u32 {
        self.pid
    }
    fn owner(&self, w: usize) -> u32 {
        let pid = self.get(w).pid;
        if self.calls == 2 && self.flip == 1 && w == self.p
            || self.calls == 2 && self.flip == 2 && w == self.shell
        {
            pid + 100
        } else {
            pid
        }
    }
    fn top(&self) -> usize {
        self.top
    }
    fn next(&self, w: usize) -> usize {
        self.get(w).next
    }
    fn parent(&self, w: usize) -> usize {
        self.get(w).parent
    }
    fn visible(&self, w: usize) -> bool {
        self.get(w).visible
    }
    fn rect(&self, w: usize) -> Option<Rect> {
        let n = self.get(w);
        n.known.then_some(n.rect)
    }
    fn worker(&self, w: usize) -> bool {
        self.get(w).class == 2
    }
    fn layered(&self, w: usize) -> bool {
        self.get(w).layered
    }
    fn child(&self, p: usize, c: ChildClass) -> usize {
        (1..self.n.len())
            .find(|i| {
                let n = self.get(*i);
                n.parent == p && n.class == if c == ChildClass::Icons { 1 } else { 2 }
            })
            .unwrap_or(0)
    }
    fn split(&mut self, _: usize, p: isize) -> bool {
        assert_eq!(self.calls, p as usize);
        self.calls += 1;
        self.split[p as usize]
    }
}
fn main() {
    let mut s = String::new();
    io::stdin().read_to_string(&mut s).unwrap();
    let mut i = s
        .split_ascii_whitespace()
        .map(|j| j.parse::<i32>().unwrap());
    macro_rules! v {
        () => {
            i.next().unwrap()
        };
    }
    macro_rules! h {
        () => {
            v!() as usize
        };
    }
    macro_rules! b {
        () => {
            v!() != 0
        };
    }
    macro_rules! r {
        () => {
            Rect {
                left: v!(),
                top: v!(),
                right: v!(),
                bottom: v!(),
            }
        };
    }
    while let Some(count) = i.next() {
        let pid = v!() as u32;
        let shell = h!();
        let p = h!();
        let top = h!();
        let surface = h!();
        let given = Shell {
            parent: h!(),
            icons: h!(),
            wallpaper: h!(),
        };
        let a = h!();
        let b = h!();
        let phases = [b!(), b!()];
        let flip = v!() as u32;
        let bounds = r!();
        let mut n = vec![N::default()];
        for _ in 0..count {
            n.push(N {
                pid: v!() as u32,
                parent: h!(),
                next: h!(),
                class: h!(),
                layered: b!(),
                visible: b!(),
                known: b!(),
                late: b!(),
                rect: r!(),
            });
        }
        let mut g = Graph {
            n,
            pid,
            shell,
            p,
            top,
            split: phases,
            flip,
            calls: 0,
        };
        let before = locate(&g, p, g.owner(shell), bounds);
        let values = [
            above(&g, a, b),
            covers(&g, a, bounds),
            given.raised(),
            given.valid(&g, surface, bounds),
            before.valid(&g, surface, bounds),
        ];
        let after = discover(&mut g, bounds);
        let d = bounds.dimensions();
        println!(
            "{} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            d.0,
            d.1,
            values[0] as i32,
            values[1] as i32,
            values[2] as i32,
            values[3] as i32,
            values[4] as i32,
            before.parent,
            before.icons,
            before.wallpaper,
            after.parent,
            after.icons,
            after.wallpaper,
            after.valid(&g, surface, bounds) as u8,
            g.calls
        );
    }
}
