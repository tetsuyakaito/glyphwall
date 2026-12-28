// SPDX-License-Identifier: GPL-3.0-or-later
//! Reuse the renderer context on an owned child with the exact same pixel
//! format. Restore the hidden drawable even on error or panic.
use super::{GetDC, ReleaseDC, H, ZERO};

#[link(name = "opengl32")]
extern "system" {
    fn wglGetCurrentContext() -> H;
    fn wglGetCurrentDC() -> H;
    fn wglMakeCurrent(dc: H, ctx: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn GetPixelFormat(dc: H) -> i32;
    fn DescribePixelFormat(dc: H, format: i32, size: u32, desc: *mut u32) -> i32;
    fn SetPixelFormat(dc: H, format: i32, desc: *const u32) -> i32;
    fn SwapBuffers(dc: H) -> i32;
}
struct Drawable {
    window: H,
    dc: H,
    previous: H,
    context: H,
}
impl Drop for Drawable {
    fn drop(&mut self) {
        unsafe {
            if self.previous != ZERO {
                wglMakeCurrent(self.previous, self.context);
            }
            ReleaseDC(self.window, self.dc);
        }
    }
}
pub(super) fn blit(
    window: H,
    draw: &mut dyn FnMut() -> Result<(), String>,
) -> Result<bool, String> {
    // Caller verified child ownership on this thread. Neither DC escapes this call.
    unsafe {
        let ctx = wglGetCurrentContext();
        let old = wglGetCurrentDC();
        if old == ZERO || ctx == ZERO {
            return Ok(false);
        }
        let dc = GetDC(window);
        if dc == ZERO {
            return Ok(false);
        }
        let mut guard = Drawable {
            window,
            dc,
            previous: ZERO,
            context: ctx,
        };
        let format = GetPixelFormat(old);
        if format == 0 {
            return Ok(false);
        }
        if GetPixelFormat(dc) == 0 {
            // Win32 PIXELFORMATDESCRIPTOR has a 40-byte ABI, DWORD alignment.
            let mut pfd = [0u32; 10];
            if DescribePixelFormat(old, format, 40, pfd.as_mut_ptr()) == 0
                || SetPixelFormat(dc, format, pfd.as_ptr()) == 0
            {
                return Ok(false);
            }
        }
        if GetPixelFormat(dc) != format {
            return Ok(false);
        }
        guard.previous = old;
        let drawn = wglMakeCurrent(dc, ctx) != 0 && draw().is_ok();
        if wglMakeCurrent(old, ctx) == 0 {
            return Err("Failed to restore Glyphfall render context".into());
        }
        guard.previous = ZERO;
        Ok(drawn)
    }
}
pub(super) fn publish(window: H) -> bool {
    unsafe {
        let dc = GetDC(window);
        if dc == ZERO {
            return false;
        }
        let ok = SwapBuffers(dc) != 0;
        ReleaseDC(window, dc);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_current_context_declines_before_drawing() {
        // Test threads have no renderer. A failed bind must never call the blit.
        assert_eq!(unsafe { wglGetCurrentContext() }, ZERO);
        assert!(!blit(ZERO, &mut || panic!("unexpected draw")).unwrap());
    }
}
