// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_win_present::*;
use std::{
    cell::RefCell,
    io::{self, Read},
};
struct Mock {
    now: i64,
    b: Rect,
    flags: u32,
    win: bool,
    visibility: bool,
    trace: RefCell<String>,
    validated_after_show: bool,
}
impl Default for Mock {
    fn default() -> Self {
        Self {
            now: 0,
            b: Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            flags: 63,
            win: false,
            visibility: false,
            trace: RefCell::new(String::new()),
            validated_after_show: false,
        }
    }
}
impl Mock {
    fn flag(&self, b: u32) -> bool {
        self.flags & (1 << b) != 0
    }
    fn log(&self, c: char) {
        self.trace.borrow_mut().push(c);
    }
}
impl Platform for Mock {
    type Frame<'a> = ();
    fn now(&self) -> i64 {
        self.now
    }
    fn bounds(&self) -> Rect {
        self.log('b');
        self.b
    }
    fn has_window(&self) -> bool {
        self.win
    }
    fn valid(&self, _: Rect) -> bool {
        self.log('v');
        self.flag(if self.validated_after_show { 4 } else { 1 })
    }
    fn visible(&self) -> bool {
        self.log('V');
        self.visibility
    }
    fn iconic(&self) -> bool {
        self.log('I');
        self.flag(7)
    }
    fn release_surface(&mut self) {
        self.log('x');
        self.win = false;
        self.visibility = false;
    }
    fn detach(&mut self) -> bool {
        self.log('d');
        let sync = self.win && self.flag(6);
        if self.win {
            self.release_surface();
        }
        sync
    }
    fn hide_window(&mut self) {
        self.log('h');
        self.visibility = false;
    }
    fn create(&mut self, _: Rect, _: Size, _: bool) -> bool {
        self.log('c');
        self.win = self.flag(0) || self.flag(8);
        self.visibility = false;
        self.flag(0)
    }
    fn copy(&mut self, _: ()) -> Result<(), String> {
        self.log('r');
        Ok(())
    }
    fn diagnostic_submit(&mut self, _: ()) -> Result<(), String> {
        self.log('w');
        Ok(())
    }
    fn publish(&mut self, _: Size, diag: bool) -> bool {
        self.log(if diag { 's' } else { 'p' });
        self.flag(2)
    }
    fn show(&mut self, diag: bool) -> bool {
        self.log(if diag { 'S' } else { 'z' });
        self.visibility = diag || self.flag(3);
        self.validated_after_show = true;
        self.visibility
    }
}
fn main() {
    let mut s = String::new();
    io::stdin().read_to_string(&mut s).unwrap();
    let mut this = Presentation::new(Mock::default(), false);
    let mut delay = -1;
    let mut out = Output {
        size: (0, 0),
        ready: false,
    };
    for line in s.lines() {
        let mut p = line.split_ascii_whitespace();
        let op = p.next().unwrap();
        macro_rules! v {
            () => {
                p.next().unwrap().parse().unwrap()
            };
        }
        this.platform.validated_after_show = false;
        this.platform.trace.get_mut().clear();
        match op {
            "n" => {
                this = Presentation::new(Mock::default(), v!());
                delay = -1;
                out = Output {
                    size: (0, 0),
                    ready: false,
                }
            }
            "t" => {
                this.platform.now = v!();
            }
            "b" => {
                this.platform.b = Rect {
                    left: v!(),
                    top: v!(),
                    right: v!(),
                    bottom: v!(),
                }
            }
            "f" => this.platform.flags = v!(),
            "j" => this.platform.visibility = v!(),
            "r" => this.refresh(),
            "a" => this.begin(),
            "y" => this.retry(),
            "h" => this.hide(),
            "p" => this.present(),
            "o" => out = this.outputs(),
            "d" => delay = this.dispatch_delay_ms(v!()),
            "u" => this.submit((v!(), v!()), ()).unwrap(),
            "i" => this.event(Event::Display),
            "l" => this.event(Event::ShellOrSettings),
            "e" => this.event(Event::Paint),
            "k" => this.event(Event::SurfaceDestroyed),
            "z" => this.event(Event::DiagnosticResize((v!(), v!()))),
            _ => panic!("bad op {op}"),
        }
        let err = match this.error() {
            "" => 0,
            PRIMARY_UNAVAILABLE => 1,
            ATTACH_FAILED => 2,
            SIZE_CHANGED => 3,
            PRESENT_FAILED => 4,
            PRE_PRESENT_CHANGED => 5,
            STACK_CHANGED => 6,
            _ => panic!("unrecognized error"),
        };
        let vis = this.visible();
        println!(
            "{} {} {} {} {} {} {} {} {} {}",
            this.generation(),
            this.deadline(),
            this.platform.win as u8,
            vis as u8,
            err,
            out.size.0,
            out.size.1,
            out.ready as u8,
            delay,
            this.platform.trace.borrow()
        );
    }
}
