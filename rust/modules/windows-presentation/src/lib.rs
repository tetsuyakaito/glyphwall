// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows desktop presentation lifecycle from the pinned Glyphfall backend.
pub use glyphfall_win_shell::Rect;
pub type Size = (i32, i32);
const MS: i64 = 1_000_000;
const FIRST_DELAY: i64 = 250 * MS;
const MAX_DELAY: i64 = 15_000 * MS;
pub const PRIMARY_UNAVAILABLE: &str = "Primary monitor unavailable. Retry when connected.";
pub const ATTACH_FAILED: &str =
    "Cannot attach the OpenGL surface behind desktop icons. Retry when Explorer is ready.";
pub const SIZE_CHANGED: &str = "Desktop size changed. Retrying.";
pub const PRESENT_FAILED: &str = "Desktop presentation failed. Retry to recreate the surface.";
pub const PRE_PRESENT_CHANGED: &str = "The desktop changed before presentation. Retrying.";
pub const STACK_CHANGED: &str = "Desktop stacking order changed. Retrying.";
pub const PRIMARY: &str = "Primary display";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    // Callers send these only for the active presentation child.
    Display,
    ShellOrSettings,
    Paint,
    DiagnosticResize(Size),
    SurfaceDestroyed,
}

pub trait Platform {
    type Frame<'a>;
    /// Nanoseconds since a monotonically advancing, nonnegative epoch.
    fn now(&self) -> i64;
    fn bounds(&self) -> Rect;
    fn has_window(&self) -> bool;
    fn valid(&self, bounds: Rect) -> bool;
    fn visible(&self) -> bool;
    fn iconic(&self) -> bool;
    fn release_surface(&mut self);
    /// True if destroying an owned child delivered a synchronous destroy notification.
    fn detach(&mut self) -> bool;
    fn hide_window(&mut self);
    fn create(&mut self, bounds: Rect, size: Size, diagnostic: bool) -> bool;
    fn copy(&mut self, frame: Self::Frame<'_>) -> Result<(), String>;
    fn diagnostic_submit(&mut self, frame: Self::Frame<'_>) -> Result<(), String>;
    fn publish(&mut self, size: Size, diagnostic: bool) -> bool;
    fn show(&mut self, diagnostic: bool) -> bool;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Output {
    pub size: Size,
    pub ready: bool,
}

pub struct Presentation<P: Platform> {
    pub platform: P,
    bounds: Rect,
    size: Size,
    diagnostic: bool,
    requested: bool,
    shown: bool,
    error: &'static str,
    generation: u64,
    check_at: i64,
    backoff: i64,
}

impl<P: Platform> Presentation<P> {
    pub fn new(platform: P, diagnostic: bool) -> Self {
        let mut state = Self {
            platform,
            bounds: Rect::default(),
            size: if diagnostic { (960, 600) } else { (0, 0) },
            diagnostic,
            requested: false,
            shown: false,
            error: "",
            generation: 0,
            check_at: 0,
            backoff: FIRST_DELAY,
        };
        state.refresh();
        state
    }

    fn detach(&mut self) {
        if self.platform.detach() {
            self.check_at = 0;
        }
        self.shown = false;
    }
    fn fail(&mut self, why: &'static str) {
        self.detach();
        self.error = why;
        self.check_at = self.platform.now().saturating_add(self.backoff);
        self.backoff = (self.backoff * 2).min(MAX_DELAY);
    }
    pub fn refresh(&mut self) {
        if self.platform.now() < self.check_at {
            return;
        }
        self.check_at = self.platform.now().saturating_add(2_000 * MS);
        if !self.diagnostic {
            let r = self.platform.bounds();
            self.bounds = r;
            if r.right <= r.left || r.bottom <= r.top {
                self.fail(PRIMARY_UNAVAILABLE);
                return;
            }
            self.size = r.dimensions();
            if self.platform.has_window()
                && (!self.platform.valid(r) || (self.shown && !self.platform.visible()))
            {
                self.detach();
            }
        }
        if !self.requested || self.platform.has_window() {
            return;
        }
        if !self
            .platform
            .create(self.bounds, self.size, self.diagnostic)
        {
            self.fail(ATTACH_FAILED);
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.error = "";
        self.backoff = FIRST_DELAY;
    }

    pub fn outputs(&mut self) -> Output {
        self.refresh();
        Output {
            size: self.size,
            ready: !self.requested || (self.platform.has_window() && !self.platform.iconic()),
        }
    }
    pub fn begin(&mut self) {
        if !self.requested {
            self.requested = true;
            self.check_at = 0;
            self.refresh();
        }
    }
    pub fn submit(&mut self, size: Size, frame: P::Frame<'_>) -> Result<(), String> {
        if !self.platform.has_window() {
            return Ok(());
        }
        if self.diagnostic {
            return self.platform.diagnostic_submit(frame);
        }
        if size != self.size {
            self.fail(SIZE_CHANGED);
            return Ok(());
        }
        self.platform.copy(frame)
    }
    pub fn present(&mut self) {
        if !self.platform.has_window() {
            return;
        }
        if !self.platform.publish(self.size, self.diagnostic) {
            self.fail(PRESENT_FAILED);
            return;
        }
        if !self.shown {
            if !self.diagnostic && !self.platform.valid(self.bounds) {
                self.fail(PRE_PRESENT_CHANGED);
                return;
            }
            if self.diagnostic {
                self.platform.show(true);
            } else if !self.platform.show(false) || !self.platform.valid(self.bounds) {
                self.fail(STACK_CHANGED);
                return;
            }
            self.shown = true;
        }
    }
    pub fn visible(&self) -> bool {
        self.shown && self.platform.visible() && !self.platform.iconic()
    }
    pub fn error(&self) -> &'static str {
        self.error
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn deadline(&self) -> i64 {
        self.check_at
    }
    pub fn retry(&mut self) {
        self.backoff = FIRST_DELAY;
        self.check_at = 0;
        self.generation = self.generation.wrapping_add(1);
    }
    pub fn hide(&mut self) {
        self.requested = false;
        if !self.diagnostic {
            self.detach();
        } else if self.platform.has_window() {
            self.platform.hide_window();
        }
        self.shown = false;
        self.error = "";
    }
    pub fn event(&mut self, event: Event) {
        match event {
            Event::Display | Event::ShellOrSettings => {
                if event == Event::Display && !self.diagnostic && self.shown {
                    self.shown = false;
                    self.platform.hide_window();
                }
                self.check_at = 0;
                self.generation = self.generation.wrapping_add(1);
            }
            Event::Paint => self.generation = self.generation.wrapping_add(1),
            Event::DiagnosticResize((w, h)) if self.diagnostic && w > 0 && h > 0 => {
                self.size = (w, h);
                self.generation = self.generation.wrapping_add(1);
            }
            Event::SurfaceDestroyed => {
                self.platform.release_surface();
                self.shown = false;
                self.check_at = 0;
            }
            _ => {}
        }
    }
    /// Time until the host needs revalidation, rounded upward to whole milliseconds.
    pub fn dispatch_delay_ms(&self, timeout: i32) -> i32 {
        let ns = self.check_at.saturating_sub(self.platform.now()).max(0);
        let delay = ((ns / MS) + i64::from(ns % MS != 0)).min(MAX_DELAY / MS) as i32;
        if timeout >= 0 {
            delay.min(timeout)
        } else {
            delay
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DibHeader {
    pub header_size: u32,
    pub width: i32,
    pub height: i32,
    pub planes: u16,
    pub bit_count: u16,
    pub compression: u32,
    pub size_image: u32,
    pub x_ppm: i32,
    pub y_ppm: i32,
    pub colors_used: u32,
    pub colors_important: u32,
}
impl DibHeader {
    pub fn for_bgra((w, h): Size) -> Option<(Self, usize)> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if len > isize::MAX as usize {
            return None;
        }
        Some((
            Self {
                header_size: 40,
                width: w,
                height: h,
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                colors_used: 0,
                colors_important: 0,
            },
            len,
        ))
    }
}

#[cfg(all(windows, target_pointer_width = "64"))]
pub mod native;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_is_positive_height_for_gl_bottom_up_rows() {
        let (h, len) = DibHeader::for_bgra((1921, 1081)).unwrap();
        assert_eq!(len, 1921 * 1081 * 4);
        assert_eq!(h.height, 1081);
        assert_eq!(h.width, 1921);
        assert_eq!(h.planes, 1);
        assert_eq!(h.bit_count, 32);
        assert_eq!(h.compression, 0);
        assert_eq!(core::mem::size_of::<DibHeader>(), 40);
    }
    #[test]
    fn empty_or_unrepresentably_large_dib_is_not_allocated() {
        for size in [(0, 5), (5, 0), (-1, 5), (i32::MAX, i32::MAX)] {
            assert!(DibHeader::for_bgra(size).is_none());
        }
    }
}
