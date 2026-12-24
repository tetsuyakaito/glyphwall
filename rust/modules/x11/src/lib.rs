//! Linux X11 fallback / RandR / click-through wallpaper host.
//! Ports platform/x11.cpp from Glyphfall commit 0f116dcf5f874911bbeea8f7b94891472deda453.
#[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
compile_error!("The Xlib ABI in this crate is verified only for LP64 Linux.");
mod ffi;
use ffi::*;
use std::{
    collections::BTreeMap,
    ffi::{c_void, CStr},
    io,
    marker::PhantomData,
    ptr::{null_mut, NonNull},
    rc::Rc,
};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub name: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub ready: bool,
}
/// Context adapter: use the existing desktop platform EGL context. A zero
/// binding means a surfaceless context; the context remains alive between outputs.
///
/// # Safety
/// The adapter must call the platform EGL API on this same thread. Treat the
/// native Display and Window as borrowed while bound; never close/destroy them.
/// These methods may only be called after opening the matching X11 display, on
/// the creating thread, with IDs and handles returned by that display/adapter.
pub unsafe trait Egl {
    unsafe fn initialize(&mut self, display: NonNull<c_void>) -> Result<(), String>;
    unsafe fn visual_id(&mut self) -> Result<i32, String>;
    unsafe fn create_window_surface(&mut self, window: u64) -> Result<NonZeroSurface, String>;
    unsafe fn bind(&mut self, surface: Option<NonZeroSurface>) -> Result<(), String>;
    unsafe fn swap(&mut self, surface: Option<NonZeroSurface>) -> Result<(), String>;
    unsafe fn release(&mut self, surface: NonZeroSurface);
    unsafe fn terminate(&mut self);
}
pub type NonZeroSurface = std::num::NonZeroUsize;
#[derive(Default)]
struct Screen {
    area: Area,
    window: Window,
    colormap: Colormap,
    surface: Option<NonZeroSurface>,
}
struct ChOwned<T> {
    p: NonNull<T>,
    cleanup: unsafe extern "C" fn(*mut T),
}
impl<T> ChOwned<T> {
    unsafe fn wrap(p: *mut T, cleanup: unsafe extern "C" fn(*mut T)) -> Option<Self> {
        Some(Self {
            p: NonNull::new(p)?,
            cleanup,
        })
    }
    fn data(&self) -> &T {
        unsafe { self.p.as_ref() }
    }
}
impl<T> Drop for ChOwned<T> {
    fn drop(&mut self) {
        unsafe { (self.cleanup)(self.p.as_ptr()) }
    }
}
const RR_SCREEN_CHANGE: u32 = 1;
const RR_CRTC_CHANGE: u32 = 2;
const RR_OUTPUT_CHANGE: u32 = 4;
const STRUCTURE_NOTIFY: i64 = 1 << 17;
const CONFIGURE_NOTIFY: i32 = 22;
const RR_SCREEN_CHANGE_NOTIFY: i32 = 0;
const RR_NOTIFY: i32 = 1;
const POLLIN: i16 = 1;
const POLLERR: i16 = 8;
const POLLHUP: i16 = 16;
const EINTR: i32 = 4;
// C++ CWOverrideRedirect | CWColormap | CWBorderPixel | CWBackPixel | CWBackingStore.
const WALL_ATTRS: u64 = (1 << 9) | (1 << 13) | (1 << 3) | (1 << 1) | (1 << 6);
pub struct X11<E: Egl> {
    egl: E,
    display: NonNull<Display>,
    root: Window,
    randr: i32,
    use_randr: bool,
    screens: BTreeMap<Vec<u8>, Screen>,
    _thread: PhantomData<Rc<()>>,
}
impl<E: Egl> X11<E> {
    pub fn connect(egl: E) -> Result<Self, String> {
        let display = unsafe { NonNull::new(XOpenDisplay(std::ptr::null())) }
            .ok_or("Cannot open X11 display. Check DISPLAY and XAUTHORITY")?;
        let d = display.as_ptr();
        let mut host = Self {
            egl,
            display,
            root: unsafe { XDefaultRootWindow(d) },
            randr: 0,
            use_randr: false,
            screens: BTreeMap::new(),
            _thread: PhantomData,
        };
        let (mut event, mut error, mut major, mut minor) = (0, 0, 0, 0);
        unsafe {
            if XShapeQueryExtension(d, &mut event, &mut error) == 0
                || XShapeQueryVersion(d, &mut major, &mut minor) == 0
                || (major, minor) < (1, 1)
            {
                return Err("X11 SHAPE 1.1 required for click-through backgrounds".into());
            }
            host.use_randr = XRRQueryExtension(d, &mut host.randr, &mut error) != 0
                && XRRQueryVersion(d, &mut major, &mut minor) != 0
                && (major, minor) >= (1, 3);
            if host.use_randr {
                XRRSelectInput(
                    d,
                    host.root,
                    (RR_SCREEN_CHANGE | RR_CRTC_CHANGE | RR_OUTPUT_CHANGE) as i32,
                );
            }
            XSelectInput(d, host.root, STRUCTURE_NOTIFY);
        }
        unsafe {
            host.egl.initialize(display)?;
        }
        host.rescan();
        Ok(host)
    }
    fn scan(&self) -> Option<BTreeMap<Vec<u8>, Area>> {
        let mut active = BTreeMap::new();
        let d = self.display.as_ptr();
        unsafe {
            if self.use_randr {
                let r = ChOwned::wrap(
                    XRRGetScreenResourcesCurrent(d, self.root),
                    XRRFreeScreenResources,
                )?;
                let v = r.data();
                if v.noutput > 0 && !v.outputs.is_null() {
                    for &id in std::slice::from_raw_parts(v.outputs, v.noutput as usize) {
                        let Some(o) =
                            ChOwned::wrap(XRRGetOutputInfo(d, r.p.as_ptr(), id), XRRFreeOutputInfo)
                        else {
                            continue;
                        };
                        let info = o.data();
                        if info.crtc == 0 {
                            continue;
                        }
                        let Some(c) = ChOwned::wrap(
                            XRRGetCrtcInfo(d, r.p.as_ptr(), info.crtc),
                            XRRFreeCrtcInfo,
                        ) else {
                            continue;
                        };
                        let k = c.data();
                        if k.width != 0 && k.height != 0 && info.namelen >= 0 {
                            let name = if info.namelen == 0 {
                                vec![]
                            } else {
                                if info.name.is_null() {
                                    continue;
                                }
                                std::slice::from_raw_parts(
                                    info.name.cast::<u8>(),
                                    info.namelen as usize,
                                )
                                .to_vec()
                            };
                            active.insert(
                                name,
                                Area {
                                    x: k.x,
                                    y: k.y,
                                    w: k.width as i32,
                                    h: k.height as i32,
                                },
                            );
                        }
                    }
                }
            } else {
                let mut a: WindowAttrs = std::mem::zeroed();
                XGetWindowAttributes(d, self.root, &mut a);
                active.insert(
                    b"X11".to_vec(),
                    Area {
                        x: 0,
                        y: 0,
                        w: a.width,
                        h: a.height,
                    },
                );
            }
        }
        Some(active)
    }
    fn remove(d: *mut Display, egl: &mut E, s: Screen) {
        if let Some(p) = s.surface {
            unsafe {
                egl.release(p);
            }
        }
        unsafe {
            if s.window != 0 {
                XDestroyWindow(d, s.window);
            }
            if s.colormap != 0 {
                XFreeColormap(d, s.colormap);
            }
        }
    }
    pub fn rescan(&mut self) {
        let Some(active) = self.scan() else { return };
        let gone: Vec<_> = self
            .screens
            .keys()
            .filter(|n| !active.contains_key(*n))
            .cloned()
            .collect();
        let d = self.display.as_ptr();
        for n in gone {
            Self::remove(d, &mut self.egl, self.screens.remove(&n).unwrap());
        }
        for (n, a) in active {
            let s = self.screens.entry(n).or_default();
            if s.window != 0 && a != s.area {
                unsafe {
                    XMoveResizeWindow(d, s.window, a.x, a.y, a.w as u32, a.h as u32);
                }
            }
            s.area = a;
        }
    }
    pub fn outputs(&self) -> impl Iterator<Item = Output> + '_ {
        self.screens.iter().map(|(n, s)| Output {
            name: n.clone(),
            w: s.area.w,
            h: s.area.h,
            ready: true,
        })
    }
    unsafe fn create(
        d: *mut Display,
        root: Window,
        egl: &mut E,
        s: &mut Screen,
    ) -> Result<(), String> {
        let id = egl.visual_id()?;
        let mut key: VisualInfo = std::mem::zeroed();
        key.visualid = id as u64;
        key.screen = XDefaultScreen(d);
        let mut count = 0;
        let v = NonNull::new(XGetVisualInfo(d, 3, &mut key, &mut count))
            .ok_or("No matching X11 visual")?;
        let visual = v.as_ref().visual;
        let depth = v.as_ref().depth;
        let mut a: SetWindowAttrs = std::mem::zeroed();
        a.override_redirect = 1;
        a.colormap = XCreateColormap(d, root, visual, 0);
        s.colormap = a.colormap;
        a.backing_store = 2;
        s.window = XCreateWindow(
            d,
            root,
            s.area.x,
            s.area.y,
            s.area.w as u32,
            s.area.h as u32,
            0,
            depth,
            1,
            visual,
            WALL_ATTRS,
            &mut a,
        );
        XFree(v.as_ptr().cast());
        XShapeCombineRectangles(d, s.window, 2, 0, 0, null_mut(), 0, 0, 0);
        XStoreName(d, s.window, c"glyphfall".as_ptr());
        let mut hints: WMHints = std::mem::zeroed();
        hints.flags = 1;
        hints.input = 0;
        XSetWMHints(d, s.window, &mut hints);
        let atom = |name: &CStr| XInternAtom(d, name.as_ptr(), 0);
        let kind = atom(c"_NET_WM_WINDOW_TYPE_DESKTOP");
        let attrs = [
            atom(c"_NET_WM_STATE_BELOW"),
            atom(c"_NET_WM_STATE_STICKY"),
            atom(c"_NET_WM_STATE_SKIP_TASKBAR"),
            atom(c"_NET_WM_STATE_SKIP_PAGER"),
        ];
        XChangeProperty(
            d,
            s.window,
            atom(c"_NET_WM_WINDOW_TYPE"),
            4,
            32,
            0,
            (&kind as *const Atom).cast(),
            1,
        );
        XChangeProperty(
            d,
            s.window,
            atom(c"_NET_WM_STATE"),
            4,
            32,
            0,
            attrs.as_ptr().cast(),
            attrs.len() as i32,
        );
        s.surface = Some(egl.create_window_surface(s.window)?);
        XLowerWindow(d, s.window);
        XMapWindow(d, s.window);
        XFlush(d);
        Ok(())
    }
    pub fn begin(&mut self, name: &[u8]) -> Result<(), String> {
        let s = self.screens.get_mut(name).ok_or("map::at")?;
        if s.window == 0 {
            unsafe {
                Self::create(self.display.as_ptr(), self.root, &mut self.egl, s)?;
            }
        }
        unsafe { self.egl.bind(s.surface) }
    }
    pub fn present(&mut self, name: &[u8]) -> Result<(), String> {
        let s = self.screens.get(name).ok_or("map::at")?;
        unsafe {
            self.egl.swap(s.surface)?;
        }
        unsafe {
            XFlush(self.display.as_ptr());
        }
        Ok(())
    }
    pub fn dispatch(&mut self, control: i32, timeout: i32) -> Result<(), String> {
        let mut changed = false;
        let d = self.display.as_ptr();
        unsafe {
            if XPending(d) == 0 {
                let mut fds = [
                    PollFd {
                        fd: XConnectionNumber(d),
                        events: POLLIN,
                        revents: 0,
                    },
                    PollFd {
                        fd: control,
                        events: POLLIN,
                        revents: 0,
                    },
                ];
                if poll(fds.as_mut_ptr(), fds.len() as u64, timeout) < 0 {
                    let errno = io::Error::last_os_error().raw_os_error().unwrap_or(0);
                    if errno != EINTR {
                        let message = CStr::from_ptr(strerror(errno)).to_string_lossy();
                        return Err(format!("poll desktop: {message}"));
                    }
                }
                let events = fds[0].revents;
                if events & (POLLHUP | POLLERR) != 0 {
                    return Err("X11 server disconnected".into());
                }
                if events & POLLIN == 0 {
                    return Ok(());
                }
            }
            while XPending(d) != 0 {
                let mut e = Event { pad: [0; 24] };
                XNextEvent(d, &mut e);
                let k = e.kind;
                if self.use_randr && k == self.randr + RR_SCREEN_CHANGE_NOTIFY {
                    XRRUpdateConfiguration(&mut e);
                }
                changed |= k == CONFIGURE_NOTIFY
                    || (self.use_randr
                        && (k == self.randr + RR_SCREEN_CHANGE_NOTIFY
                            || k == self.randr + RR_NOTIFY));
            }
        }
        if changed {
            self.rescan();
        }
        Ok(())
    }
}
impl<E: Egl> Drop for X11<E> {
    fn drop(&mut self) {
        let d = self.display.as_ptr();
        for (_, s) in std::mem::take(&mut self.screens) {
            Self::remove(d, &mut self.egl, s);
        }
        unsafe {
            self.egl.terminate();
        }
        unsafe {
            XCloseDisplay(d);
        }
    }
}
#[doc(hidden)]
pub fn abi_probe() -> Vec<usize> {
    ffi::abi()
}

#[cfg(not(feature = "mock"))]
pub mod desktop_egl;
