use glyphfall_x11::{abi_probe, Egl, NonZeroSurface, X11};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    io::{self, BufRead},
    ptr::NonNull,
};
extern "C" {
    fn mm_clear();
    fn mm_reset();
    fn mm_log() -> *const c_char;
    fn mm_boot(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32, g: i32, h: i32, i: i32, j: i32);
    fn mm_setroot(w: i32, h: i32);
    fn mm_scan(s: i32);
    fn mm_monitor(name: *const c_char, state: i32, x: i32, y: i32, w: i32, h: i32, out: i32);
    fn mm_pending(a: i32, b: i32, c: i32);
    fn mm_event(e: i32);
    fn mm_fails(a: i32, b: i32, c: i32);
    fn mm_egl_init() -> i32;
    fn mm_visual(p: *mut i32) -> i32;
    fn mm_create(w: u64) -> usize;
    fn mm_bind(s: usize) -> i32;
    fn mm_swap(s: usize) -> i32;
    fn mm_release(s: usize);
    fn mm_terminate();
}
struct Mock {
    initialized: bool,
}
unsafe impl Egl for Mock {
    unsafe fn initialize(&mut self, _: NonNull<c_void>) -> Result<(), String> {
        if unsafe { mm_egl_init() } != 0 {
            self.initialized = true;
            Ok(())
        } else {
            Err("Cannot initialize EGL display".into())
        }
    }
    unsafe fn visual_id(&mut self) -> Result<i32, String> {
        let mut v = 0;
        if unsafe { mm_visual(&mut v) } != 0 {
            Ok(v)
        } else {
            Err("Missing EGL visual ID".into())
        }
    }
    unsafe fn create_window_surface(&mut self, w: u64) -> Result<NonZeroSurface, String> {
        NonZeroSurface::new(unsafe { mm_create(w) })
            .ok_or_else(|| "Cannot create X11 EGL surface".into())
    }
    unsafe fn bind(&mut self, s: Option<NonZeroSurface>) -> Result<(), String> {
        if unsafe { mm_bind(s.map_or(0, NonZeroSurface::get)) } != 0 {
            Ok(())
        } else {
            Err("Cannot bind desktop EGL surface".into())
        }
    }
    unsafe fn swap(&mut self, s: Option<NonZeroSurface>) -> Result<(), String> {
        if unsafe { mm_swap(s.map_or(0, NonZeroSurface::get)) } != 0 {
            Ok(())
        } else {
            Err("Desktop presentation failed".into())
        }
    }
    unsafe fn release(&mut self, s: NonZeroSurface) {
        unsafe {
            mm_release(s.get());
        }
    }
    unsafe fn terminate(&mut self) {
        if self.initialized {
            unsafe {
                mm_terminate();
            }
        }
    }
}
fn main() {
    let mut host = None;
    for line in io::stdin().lock().lines() {
        let l = line.unwrap();
        let mut w = l.split_ascii_whitespace();
        let op = w.next().unwrap();
        if op == "ABI" {
            for n in abi_probe() {
                print!("{n} ");
            }
            println!();
            continue;
        }
        unsafe {
            mm_clear();
        }
        let v: Vec<_> = w.collect();
        let n = |i: usize| v[i].parse::<i32>().unwrap();
        let r: Result<(), String> = (|| {
            unsafe {
                match op {
                    "RESET" => {
                        host = None;
                        mm_reset();
                    }
                    "BOOT" => mm_boot(n(0), n(1), n(2), n(3), n(4), n(5), n(6), n(7), n(8), n(9)),
                    "ROOT" => mm_setroot(n(0), n(1)),
                    "SCAN" => mm_scan(n(0)),
                    "MON" => {
                        let name = CString::new(v[0]).unwrap();
                        mm_monitor(name.as_ptr(), n(1), n(2), n(3), n(4), n(5), n(6));
                    }
                    "OPEN" => host = Some(X11::connect(Mock { initialized: false })?),
                    "DROP" => host = None,
                    "BEGIN" => host.as_mut().unwrap().begin(v[0].as_bytes())?,
                    "PRESENT" => host.as_mut().unwrap().present(v[0].as_bytes())?,
                    "RESCAN" => host.as_mut().unwrap().rescan(),
                    "POLL" => mm_pending(n(0), n(1), n(2)),
                    "QUEUE" => mm_event(n(0)),
                    "DISPATCH" => host.as_mut().unwrap().dispatch(n(0), n(1))?,
                    "FAILS" => mm_fails(n(0), n(1), n(2)),
                    _ => panic!("unknown operation"),
                }
            }
            Ok(())
        })();
        print!("{}", unsafe { CStr::from_ptr(mm_log()) }.to_string_lossy());
        if let Err(e) = r {
            print!("ERR {e}|");
        }
        if let Some(h) = &host {
            for o in h.outputs() {
                print!(
                    "OUT {} {} {} {}|",
                    String::from_utf8_lossy(&o.name),
                    o.w,
                    o.h,
                    i32::from(o.ready)
                );
            }
        }
        println!();
    }
}
