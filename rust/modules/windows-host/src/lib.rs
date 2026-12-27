// SPDX-License-Identifier: GPL-3.0-or-later
//! Explorer host discovery and ordering validation, independent from renderer and event loop.
//! Handles are opaque, including zero/null. Calls deliberately re-query ownership on each pass.
pub type Handle = usize;
#[derive(Default, Debug, Copy, Clone, Eq, PartialEq)]
#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub fn dimensions(self) -> (i32, i32) {
        (
            self.right.wrapping_sub(self.left),
            self.bottom.wrapping_sub(self.top),
        )
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum ChildClass {
    Icons,
    Worker,
}
pub trait Windows {
    fn shell(&self) -> Handle;
    fn progman(&self) -> Handle;
    fn process(&self) -> u32;
    fn owner(&self, w: Handle) -> u32;
    fn top(&self) -> Handle;
    fn next(&self, w: Handle) -> Handle;
    fn parent(&self, w: Handle) -> Handle;
    fn visible(&self, w: Handle) -> bool;
    fn rect(&self, w: Handle) -> Option<Rect>;
    fn worker(&self, w: Handle) -> bool;
    fn layered(&self, w: Handle) -> bool;
    fn child(&self, parent: Handle, class: ChildClass) -> Handle;
    /// Requests the Explorer split using the original two bounded phases.
    fn split(&mut self, progman: Handle, phase: isize) -> bool;
}
pub fn above<W: Windows>(w: &W, mut first: Handle, second: Handle) -> bool {
    for _ in 0..512 {
        if first == 0 {
            break;
        }
        first = w.next(first);
        if first == second {
            return true;
        }
    }
    false
}
pub fn covers<W: Windows>(w: &W, window: Handle, b: Rect) -> bool {
    w.visible(window)
        && w.rect(window).is_some_and(|r| {
            r.left <= b.left && r.top <= b.top && r.right >= b.right && r.bottom >= b.bottom
        })
}
#[derive(Default, Debug, Copy, Clone, Eq, PartialEq)]
pub struct Shell {
    pub parent: Handle,
    pub icons: Handle,
    pub wallpaper: Handle,
}
impl Shell {
    pub fn raised(self) -> bool {
        self.parent != self.wallpaper
    }
    pub fn valid<W: Windows>(self, w: &W, surface: Handle, bounds: Rect) -> bool {
        let pid = w.owner(w.shell());
        if pid == 0
            || w.owner(surface) != w.process()
            || w.owner(self.parent) != pid
            || w.owner(self.icons) != pid
            || w.owner(self.wallpaper) != pid
            || w.parent(surface) != self.parent
            || !covers(w, self.parent, bounds)
            || w.rect(surface) != Some(bounds)
        {
            return false;
        }
        if self.raised() {
            w.parent(self.icons) == self.parent
                && w.parent(self.wallpaper) == self.parent
                && above(w, self.icons, surface)
                && above(w, surface, self.wallpaper)
        } else {
            w.parent(self.icons) != self.parent && above(w, w.parent(self.icons), self.parent)
        }
    }
}
pub fn locate<W: Windows>(w: &W, progman: Handle, pid: u32, b: Rect) -> Shell {
    let mut icons = w.child(progman, ChildClass::Icons);
    let worker = w.child(progman, ChildClass::Worker);
    if icons != 0
        && worker != 0
        && w.owner(icons) == pid
        && w.owner(worker) == pid
        && w.layered(icons)
        && above(w, icons, worker)
        && covers(w, progman, b)
    {
        return Shell {
            parent: progman,
            icons,
            wallpaper: worker,
        };
    }
    icons = 0;
    let mut top = w.top();
    for _ in 0..4096 {
        if top == 0 {
            break;
        }
        if w.owner(top) == pid {
            let is_worker = w.worker(top);
            if top == progman || is_worker {
                let view = w.child(top, ChildClass::Icons);
                if view != 0 {
                    if w.owner(view) == pid {
                        icons = view;
                    }
                } else if icons != 0 && is_worker && covers(w, top, b) {
                    return Shell {
                        parent: top,
                        icons,
                        wallpaper: top,
                    };
                }
            }
        }
        top = w.next(top);
    }
    Shell::default()
}
/// Call only when a wallpaper frame is ready, as in the pinned backend.
pub fn discover<W: Windows>(w: &mut W, b: Rect) -> Shell {
    let pid = w.owner(w.shell());
    let p = w.progman();
    if pid == 0 || p == 0 || w.owner(p) != pid {
        return Shell::default();
    }
    let s = locate(w, p, pid, b);
    if s.parent != 0 {
        return s;
    }
    for phase in [0, 1] {
        if !w.split(p, phase) {
            return Shell::default();
        }
    }
    if w.owner(p) != pid || w.owner(w.shell()) != pid {
        return Shell::default();
    }
    locate(w, p, pid, b)
}
#[cfg(all(windows, target_pointer_width = "64"))]
pub mod native;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_dimensions_not_absolute() {
        let r = Rect {
            left: 10,
            top: -5,
            right: 2,
            bottom: 0,
        };
        assert_eq!(r.dimensions(), (-8, 5));
        assert_eq!(core::mem::size_of::<Rect>(), 16);
    }
    #[test]
    fn raised_depends_only_on_parent_and_wallpaper_identity() {
        let none = Shell::default();
        assert!(!none.raised());
        let classic = Shell {
            parent: 5,
            icons: 2,
            wallpaper: 5,
        };
        assert!(!classic.raised());
        assert!(Shell {
            wallpaper: 3,
            ..classic
        }
        .raised());
    }
}
