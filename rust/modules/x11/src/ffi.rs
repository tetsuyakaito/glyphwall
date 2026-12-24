//! Xlib/XRandR/XShape public ABI for Linux LP64. The comparison checks C layouts.
#![allow(non_snake_case)]
use std::ffi::{c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
pub(crate) type Display = c_void;
pub(crate) type Window = c_ulong;
pub(crate) type Atom = c_ulong;
pub(crate) type Colormap = c_ulong;
pub(crate) type Visual = c_void;
pub(crate) type Bool = c_int;

#[repr(C)]
pub(crate) struct ScreenResources {
    pub timestamp: c_ulong,
    pub config_timestamp: c_ulong,
    pub ncrtc: c_int,
    pub crtcs: *mut c_ulong,
    pub noutput: c_int,
    pub outputs: *mut c_ulong,
    pub nmode: c_int,
    pub modes: *mut c_void,
}
#[repr(C)]
pub(crate) struct OutputInfo {
    pub timestamp: c_ulong,
    pub crtc: c_ulong,
    pub name: *mut c_char,
    pub namelen: c_int,
    pub mm_width: c_ulong,
    pub mm_height: c_ulong,
    pub connection: c_ushort,
    pub subpixel_order: c_ushort,
    pub ncrtc: c_int,
    pub crtcs: *mut c_ulong,
    pub nclone: c_int,
    pub clones: *mut c_ulong,
    pub nmode: c_int,
    pub npreferred: c_int,
    pub modes: *mut c_ulong,
}
#[repr(C)]
pub(crate) struct CrtcInfo {
    pub timestamp: c_ulong,
    pub x: c_int,
    pub y: c_int,
    pub width: c_uint,
    pub height: c_uint,
    pub mode: c_ulong,
    pub rotation: c_ushort,
    pub noutput: c_int,
    pub outputs: *mut c_ulong,
    pub rotations: c_ushort,
    pub npossible: c_int,
    pub possible: *mut c_ulong,
}
#[repr(C)]
pub(crate) struct WindowAttrs {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub border_width: c_int,
    pub depth: c_int,
    pub visual: *mut Visual,
    pub root: Window,
    pub class: c_int,
    pub bit_gravity: c_int,
    pub win_gravity: c_int,
    pub backing_store: c_int,
    pub backing_planes: c_ulong,
    pub backing_pixel: c_ulong,
    pub save_under: Bool,
    pub colormap: Colormap,
    pub map_installed: Bool,
    pub map_state: c_int,
    pub all_event_masks: c_long,
    pub your_event_mask: c_long,
    pub do_not_propagate_mask: c_long,
    pub override_redirect: Bool,
    pub screen: *mut c_void,
}
#[repr(C)]
pub(crate) struct SetWindowAttrs {
    pub background_pixmap: c_ulong,
    pub background_pixel: c_ulong,
    pub border_pixmap: c_ulong,
    pub border_pixel: c_ulong,
    pub bit_gravity: c_int,
    pub win_gravity: c_int,
    pub backing_store: c_int,
    pub backing_planes: c_ulong,
    pub backing_pixel: c_ulong,
    pub save_under: Bool,
    pub event_mask: c_long,
    pub do_not_propagate_mask: c_long,
    pub override_redirect: Bool,
    pub colormap: Colormap,
    pub cursor: c_ulong,
}
#[repr(C)]
pub(crate) struct VisualInfo {
    pub visual: *mut Visual,
    pub visualid: c_ulong,
    pub screen: c_int,
    pub depth: c_int,
    pub class: c_int,
    pub red_mask: c_ulong,
    pub green_mask: c_ulong,
    pub blue_mask: c_ulong,
    pub colormap_size: c_int,
    pub bits_per_rgb: c_int,
}
#[repr(C)]
pub(crate) struct WMHints {
    pub flags: c_long,
    pub input: Bool,
    pub initial_state: c_int,
    pub icon_pixmap: c_ulong,
    pub icon_window: Window,
    pub icon_x: c_int,
    pub icon_y: c_int,
    pub icon_mask: c_ulong,
    pub window_group: c_ulong,
}
#[repr(C)]
pub(crate) union Event {
    pub kind: c_int,
    pub pad: [c_long; 24],
}
#[repr(C)]
pub(crate) struct PollFd {
    pub fd: c_int,
    pub events: c_short,
    pub revents: c_short,
}

#[cfg_attr(not(feature = "mock"), link(name = "X11"))]
extern "C" {
    pub(crate) fn XOpenDisplay(name: *const c_char) -> *mut Display;
    pub(crate) fn XCloseDisplay(d: *mut Display) -> c_int;
    pub(crate) fn XDefaultRootWindow(d: *mut Display) -> Window;
    pub(crate) fn XDefaultScreen(d: *mut Display) -> c_int;
    pub(crate) fn XConnectionNumber(d: *mut Display) -> c_int;
    pub(crate) fn XSelectInput(d: *mut Display, w: Window, mask: c_long) -> c_int;
    pub(crate) fn XGetWindowAttributes(d: *mut Display, w: Window, a: *mut WindowAttrs) -> c_int;
    pub(crate) fn XGetVisualInfo(
        d: *mut Display,
        mask: c_long,
        query: *mut VisualInfo,
        n: *mut c_int,
    ) -> *mut VisualInfo;
    pub(crate) fn XFree(a: *mut c_void) -> c_int;
    pub(crate) fn XCreateColormap(
        d: *mut Display,
        w: Window,
        visual: *mut Visual,
        alloc: c_int,
    ) -> Colormap;
    pub(crate) fn XFreeColormap(d: *mut Display, c: Colormap) -> c_int;
    pub(crate) fn XCreateWindow(
        d: *mut Display,
        root: Window,
        x: c_int,
        y: c_int,
        w: c_uint,
        h: c_uint,
        border: c_uint,
        depth: c_int,
        class: c_uint,
        visual: *mut Visual,
        mask: c_ulong,
        a: *mut SetWindowAttrs,
    ) -> Window;
    pub(crate) fn XDestroyWindow(d: *mut Display, w: Window) -> c_int;
    pub(crate) fn XMoveResizeWindow(
        d: *mut Display,
        w: Window,
        x: c_int,
        y: c_int,
        wi: c_uint,
        h: c_uint,
    ) -> c_int;
    pub(crate) fn XStoreName(d: *mut Display, w: Window, name: *const c_char) -> c_int;
    pub(crate) fn XSetWMHints(d: *mut Display, w: Window, hints: *mut WMHints) -> c_int;
    pub(crate) fn XInternAtom(d: *mut Display, name: *const c_char, only: Bool) -> Atom;
    pub(crate) fn XChangeProperty(
        d: *mut Display,
        w: Window,
        property: Atom,
        kind: Atom,
        format: c_int,
        mode: c_int,
        data: *const c_uchar,
        count: c_int,
    ) -> c_int;
    pub(crate) fn XLowerWindow(d: *mut Display, w: Window) -> c_int;
    pub(crate) fn XMapWindow(d: *mut Display, w: Window) -> c_int;
    pub(crate) fn XFlush(d: *mut Display) -> c_int;
    pub(crate) fn XPending(d: *mut Display) -> c_int;
    pub(crate) fn XNextEvent(d: *mut Display, e: *mut Event) -> c_int;
}
#[cfg_attr(not(feature = "mock"), link(name = "Xrandr"))]
extern "C" {
    pub(crate) fn XRRQueryExtension(d: *mut Display, event: *mut c_int, error: *mut c_int) -> Bool;
    pub(crate) fn XRRQueryVersion(d: *mut Display, major: *mut c_int, minor: *mut c_int) -> c_int;
    pub(crate) fn XRRSelectInput(d: *mut Display, w: Window, mask: c_int);
    pub(crate) fn XRRGetScreenResourcesCurrent(d: *mut Display, w: Window) -> *mut ScreenResources;
    pub(crate) fn XRRFreeScreenResources(r: *mut ScreenResources);
    pub(crate) fn XRRGetOutputInfo(
        d: *mut Display,
        r: *mut ScreenResources,
        id: c_ulong,
    ) -> *mut OutputInfo;
    pub(crate) fn XRRFreeOutputInfo(v: *mut OutputInfo);
    pub(crate) fn XRRGetCrtcInfo(
        d: *mut Display,
        r: *mut ScreenResources,
        id: c_ulong,
    ) -> *mut CrtcInfo;
    pub(crate) fn XRRFreeCrtcInfo(v: *mut CrtcInfo);
    pub(crate) fn XRRUpdateConfiguration(e: *mut Event) -> c_int;
}
#[cfg_attr(not(feature = "mock"), link(name = "Xext"))]
extern "C" {
    pub(crate) fn XShapeQueryExtension(
        d: *mut Display,
        event: *mut c_int,
        error: *mut c_int,
    ) -> Bool;
    pub(crate) fn XShapeQueryVersion(
        d: *mut Display,
        major: *mut c_int,
        minor: *mut c_int,
    ) -> c_int;
    pub(crate) fn XShapeCombineRectangles(
        d: *mut Display,
        w: Window,
        kind: c_int,
        x: c_int,
        y: c_int,
        rects: *mut c_void,
        n: c_int,
        op: c_int,
        ordering: c_int,
    );
}
extern "C" {
    pub(crate) fn poll(p: *mut PollFd, n: c_ulong, ms: c_int) -> c_int;
    pub(crate) fn strerror(e: c_int) -> *const c_char;
}
// Mirror these assertions in oracle/abi.cpp against the actual headers.
pub(crate) fn abi() -> Vec<usize> {
    use std::mem::{offset_of, size_of};
    vec![
        size_of::<ScreenResources>(),
        offset_of!(ScreenResources, noutput),
        offset_of!(ScreenResources, outputs),
        size_of::<OutputInfo>(),
        offset_of!(OutputInfo, crtc),
        offset_of!(OutputInfo, name),
        offset_of!(OutputInfo, namelen),
        size_of::<CrtcInfo>(),
        offset_of!(CrtcInfo, x),
        offset_of!(CrtcInfo, width),
        offset_of!(CrtcInfo, height),
        size_of::<WindowAttrs>(),
        offset_of!(WindowAttrs, width),
        offset_of!(WindowAttrs, height),
        size_of::<SetWindowAttrs>(),
        offset_of!(SetWindowAttrs, backing_store),
        offset_of!(SetWindowAttrs, override_redirect),
        offset_of!(SetWindowAttrs, colormap),
        size_of::<VisualInfo>(),
        offset_of!(VisualInfo, depth),
        offset_of!(VisualInfo, visualid),
        offset_of!(VisualInfo, screen),
        size_of::<WMHints>(),
        offset_of!(WMHints, input),
        size_of::<Event>(),
        std::mem::align_of::<Event>(),
        size_of::<PollFd>(),
        offset_of!(PollFd, revents),
    ]
}
