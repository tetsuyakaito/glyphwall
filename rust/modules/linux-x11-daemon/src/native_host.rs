// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux backend selection and native host adaptation.
use crate::{Host, Output};
use glyphfall_wayland::Wayland;
use glyphfall_x11::{desktop_egl::DesktopEgl, X11};
use std::os::fd::RawFd;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendKind {
    Wayland,
    X11,
}
impl BackendKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Wayland => "wayland",
            Self::X11 => "x11",
        }
    }
}
/// The pinned policy tests for presence, not a nonempty value. When auto
/// selects Wayland, an initialization failure remains a Wayland error; only
/// absence of both selectors chooses X11. Explicit requests always win.
pub fn choose_kind(
    requested: &str,
    wayland_display: bool,
    wayland_socket: bool,
) -> Result<BackendKind, String> {
    match requested {
        "x11" => Ok(BackendKind::X11),
        "wayland" => Ok(BackendKind::Wayland),
        "auto" if wayland_display || wayland_socket => Ok(BackendKind::Wayland),
        "auto" => Ok(BackendKind::X11),
        _ => Err("Expected backend auto, wayland or x11".into()),
    }
}
pub fn connect_selected<T>(
    requested: &str,
    wayland_display: bool,
    wayland_socket: bool,
    connect: impl FnOnce(BackendKind) -> Result<T, String>,
) -> Result<T, String> {
    connect(choose_kind(requested, wayland_display, wayland_socket)?)
}

impl Host for Wayland {
    fn outputs(&self) -> Result<Vec<Output>, String> {
        Ok(Wayland::outputs(self)
            .map(|o| Output {
                name: o.name,
                size: [o.size.w, o.size.h],
                ready: o.ready,
            })
            .collect())
    }
    fn begin(&mut self, name: &str) -> Result<(), String> {
        Wayland::begin(self, name)
    }
    fn present(&mut self, name: &str) -> Result<(), String> {
        Wayland::present(self, name)
    }
    fn dispatch(&mut self, fd: RawFd, timeout_ms: i32) -> Result<(), String> {
        Wayland::dispatch(self, fd, timeout_ms)
    }
    fn name(&self) -> &'static str {
        "wayland"
    }
}

pub enum NativeHost {
    Wayland(Box<Wayland>),
    X11(Box<X11<DesktopEgl>>),
}
impl NativeHost {
    pub fn connect(requested: &str) -> Result<Self, String> {
        connect_selected(
            requested,
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            std::env::var_os("WAYLAND_SOCKET").is_some(),
            |kind| match kind {
                BackendKind::Wayland => Wayland::connect().map(|w| Self::Wayland(Box::new(w))),
                BackendKind::X11 => {
                    X11::connect(DesktopEgl::default()).map(|x| Self::X11(Box::new(x)))
                }
            },
        )
    }
    fn host(&self) -> &dyn Host {
        match self {
            Self::Wayland(w) => w.as_ref(),
            Self::X11(x) => x.as_ref(),
        }
    }
    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Wayland(w) => w.as_mut(),
            Self::X11(x) => x.as_mut(),
        }
    }
}
impl Host for NativeHost {
    fn outputs(&self) -> Result<Vec<Output>, String> {
        self.host().outputs()
    }
    fn begin(&mut self, name: &str) -> Result<(), String> {
        self.host_mut().begin(name)
    }
    fn present(&mut self, name: &str) -> Result<(), String> {
        self.host_mut().present(name)
    }
    fn dispatch(&mut self, fd: RawFd, timeout_ms: i32) -> Result<(), String> {
        self.host_mut().dispatch(fd, timeout_ms)
    }
    fn name(&self) -> &'static str {
        self.host().name()
    }
}
