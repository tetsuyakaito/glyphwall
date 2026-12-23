// SPDX-License-Identifier: GPL-3.0-or-later
//! Ordinary Linux x86_64 AF_UNIX/SOCK_SEQPACKET ready fd, never alternative endpoints.
use crate::{OpenError, Peer};
use glyphfall_linux_transport::{address_length_check, runtime};
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
};
const AF_UNIX: c_int = 1;
const SOCK_SEQPACKET: c_int = 5;
const SOCK_CLOEXEC: c_int = 0o2000000;
const SOCK_NONBLOCK: c_int = 0o4000;
const MSG_NOSIGNAL: c_int = 0x4000;
const MSG_TRUNC: c_int = 0x20;
const ENOENT: c_int = 2;
#[repr(C)]
struct Address {
    family: u16,
    path: [u8; 108],
}
extern "C" {
    fn socket(domain: c_int, typ: c_int, proto: c_int) -> c_int;
    fn connect(fd: c_int, addr: *const c_void, len: u32) -> c_int;
    fn send(fd: c_int, bytes: *const c_void, len: usize, flags: c_int) -> isize;
    fn recv(fd: c_int, bytes: *mut c_void, len: usize, flags: c_int) -> isize;
    fn strerror(error: c_int) -> *const c_char;
}
fn describe(code: c_int) -> String {
    // Immediate conversion; errno is captured before any other operation.
    unsafe { CStr::from_ptr(strerror(code)) }
        .to_string_lossy()
        .into_owned()
}
fn io_errno() -> c_int {
    io::Error::last_os_error().raw_os_error().unwrap_or(5)
}
fn failure(message: String) -> OpenError {
    OpenError {
        message,
        absent: false,
    }
}
pub struct Native(OwnedFd);
impl Native {
    pub fn open() -> Result<Box<dyn Peer>, OpenError> {
        let path = runtime().map_err(failure)?;
        address_length_check(path.as_os_str()).map_err(failure)?;
        // Zero-terminated exactly like the original sockaddr_un.
        let mut addr = Address {
            family: AF_UNIX as u16,
            path: [0; 108],
        };
        let raw = path.as_os_str().as_bytes();
        addr.path[..raw.len()].copy_from_slice(raw);
        let fd = unsafe { socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC | SOCK_NONBLOCK, 0) };
        if fd < 0 {
            return Err(failure(format!("Create client: {}", describe(io_errno()))));
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let len = std::mem::size_of::<Address>() as u32;
        if unsafe { connect(fd.as_raw_fd(), (&addr as *const Address).cast(), len) } != 0 {
            let code = io_errno();
            return Err(OpenError {
                message: format!(
                    "Cannot reach {}. Start glyphfall daemon: {}",
                    path.display(),
                    describe(code)
                ),
                absent: code == ENOENT,
            });
        }
        Ok(Box::new(Self(fd)))
    }
}
impl Peer for Native {
    fn fd(&self) -> Option<i32> {
        Some(self.0.as_raw_fd())
    }
    fn send(&mut self, packet: &[u8]) -> Option<usize> {
        usize::try_from(unsafe {
            send(
                self.0.as_raw_fd(),
                packet.as_ptr().cast(),
                packet.len(),
                MSG_NOSIGNAL,
            )
        })
        .ok()
    }
    fn receive(&mut self, packet: &mut [u8]) -> Result<usize, String> {
        let n = unsafe {
            recv(
                self.0.as_raw_fd(),
                packet.as_mut_ptr().cast(),
                packet.len(),
                MSG_TRUNC,
            )
        };
        usize::try_from(n).map_err(|_| format!("Read control packet: {}", describe(io_errno())))
    }
}
