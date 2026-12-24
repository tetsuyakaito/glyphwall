#![allow(non_snake_case)]
use std::ffi::{c_char, c_void, CStr};
use std::ptr::{null, null_mut};
pub type P = *mut c_void;
#[repr(C)]
pub struct Interface {
    pub name: *const c_char,
    version: i32,
    methods_count: i32,
    methods: P,
    events_count: i32,
    events: P,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union A {
    pub i: i32,
    pub u: u32,
    pub s: *const c_char,
    pub o: P,
}
impl A {
    pub const fn empty() -> Self {
        Self { o: null_mut() }
    }
}
#[repr(C)]
pub struct Poll {
    pub fd: i32,
    pub events: i16,
    pub revents: i16,
}
#[link(name = "wayland-client")]
extern "C" {
    pub static wl_registry_interface: Interface;
    pub static wl_compositor_interface: Interface;
    pub static wl_output_interface: Interface;
    pub static wl_surface_interface: Interface;
    pub static wl_region_interface: Interface;
    pub static wl_callback_interface: Interface;
    pub static zwlr_layer_shell_v1_interface: Interface;
    pub static zwlr_layer_surface_v1_interface: Interface;
    pub static wp_viewporter_interface: Interface;
    pub static wp_viewport_interface: Interface;
    pub fn wl_display_connect(name: *const c_char) -> P;
    pub fn wl_display_disconnect(d: P);
    pub fn wl_display_roundtrip(d: P) -> i32;
    pub fn wl_display_dispatch_pending(d: P) -> i32;
    pub fn wl_display_prepare_read(d: P) -> i32;
    pub fn wl_display_cancel_read(d: P);
    pub fn wl_display_read_events(d: P) -> i32;
    pub fn wl_display_flush(d: P) -> i32;
    pub fn wl_display_get_fd(d: P) -> i32;
    pub fn wl_proxy_get_version(p: P) -> u32;
    pub fn wl_proxy_destroy(p: P);
    fn wl_proxy_add_listener(p: P, imp: *const c_void, data: P) -> i32;
    fn wl_proxy_marshal_array_flags(
        p: P,
        op: u32,
        iface: *const Interface,
        version: u32,
        flags: u32,
        args: *mut A,
    ) -> P;
}
#[link(name = "wayland-egl")]
extern "C" {
    pub fn wl_egl_window_create(s: P, w: i32, h: i32) -> P;
    pub fn wl_egl_window_resize(win: P, w: i32, h: i32, dx: i32, dy: i32);
    pub fn wl_egl_window_destroy(win: P);
}
extern "C" {
    pub fn poll(fd: *mut Poll, n: usize, ms: i32) -> i32;
    pub fn strerror(code: i32) -> *const c_char;
}
pub unsafe fn listener<T>(p: P, v: &'static T, data: P) -> Result<(), String> {
    if p.is_null() || wl_proxy_add_listener(p, (v as *const T).cast(), data) != 0 {
        Err("Cannot attach Wayland protocol listener".into())
    } else {
        Ok(())
    }
}
pub unsafe fn request(p: P, op: u32, mut a: impl AsMut<[A]>) {
    let a = a.as_mut();
    wl_proxy_marshal_array_flags(
        p,
        op,
        null(),
        wl_proxy_get_version(p),
        0,
        if a.is_empty() {
            null_mut()
        } else {
            a.as_mut_ptr()
        },
    );
}
pub unsafe fn new<T: AsMut<[A]>>(p: P, op: u32, iface: &Interface, mut a: T) -> Result<P, String> {
    let x = wl_proxy_marshal_array_flags(
        p,
        op,
        iface,
        wl_proxy_get_version(p),
        0,
        a.as_mut().as_mut_ptr(),
    );
    if x.is_null() {
        Err(format!(
            "Cannot allocate Wayland {}",
            CStr::from_ptr(iface.name).to_string_lossy()
        ))
    } else {
        Ok(x)
    }
}
pub unsafe fn bind(reg: P, id: u32, iface: &Interface, v: u32) -> Result<P, String> {
    let x = wl_proxy_marshal_array_flags(
        reg,
        0,
        iface,
        v,
        0,
        [A { u: id }, A { s: iface.name }, A { u: v }, A::empty()].as_mut_ptr(),
    );
    if x.is_null() {
        Err("Cannot bind Wayland global".into())
    } else {
        Ok(x)
    }
}
pub unsafe fn destructor(p: P, op: u32) {
    if !p.is_null() {
        wl_proxy_marshal_array_flags(p, op, null(), wl_proxy_get_version(p), 1, null_mut());
    }
}
pub unsafe fn discard(p: P) {
    if !p.is_null() {
        wl_proxy_destroy(p);
    }
}
