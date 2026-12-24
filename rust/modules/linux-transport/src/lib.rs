// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux x86-64 SOCK_SEQPACKET transport; JSON is handled by the wire crate.
#![cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
mod listener;
pub use listener::{Accepted, Listener, ServerPeer};
use std::{
    env,
    ffi::{CStr, CString, OsStr},
    fs, io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        raw::{c_char, c_int, c_short, c_uint, c_void},
        unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::MetadataExt,
        },
    },
    path::{Path, PathBuf},
};
const PRIVATE: &str = "Set XDG_RUNTIME_DIR to a private directory owned by your user (mode 0700)";
const SOCKNAME: &[u8] = b"glyphfall.sock";
const LIMIT: usize = 65536;
const AF_UNIX: c_int = 1;
const SOCK_SEQPACKET: c_int = 5;
const CLOEXEC: c_int = 0o2000000;
const NONBLOCK: c_int = 0o4000;
#[repr(C)]
struct Address {
    family: u16,
    path: [u8; 108],
}
#[repr(C)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}
extern "C" {
    fn getuid() -> c_uint;
    fn socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int;
    fn connect(fd: c_int, addr: *const c_void, len: c_uint) -> c_int;
    fn poll(fds: *mut PollFd, nfds: usize, timeout: c_int) -> c_int;
    fn recv(fd: c_int, buf: *mut c_void, len: usize, flags: c_int) -> isize;
    fn send(fd: c_int, buf: *const c_void, len: usize, flags: c_int) -> isize;
    fn strerror(err: c_int) -> *const c_char;
}
/// Joins with POSIX std::filesystem::path separator behavior, retaining lexical spelling.
fn join_bytes(left: &Path, right: &[u8]) -> PathBuf {
    let mut bytes = left.as_os_str().as_bytes().to_vec();
    if !bytes.is_empty() && bytes.last() != Some(&b'/') {
        bytes.push(b'/');
    }
    bytes.extend_from_slice(right);
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}
pub fn runtime_at(raw: &OsStr, uid: u32) -> Result<PathBuf, String> {
    let p = Path::new(raw);
    if !p.is_absolute() {
        return Err(PRIVATE.into());
    }
    let md = fs::metadata(p).map_err(|_| PRIVATE.to_string())?;
    if !md.is_dir() || md.uid() != uid || (md.mode() & 0o077) != 0 {
        return Err(PRIVATE.into());
    }
    Ok(join_bytes(p, SOCKNAME))
}
pub fn runtime() -> Result<PathBuf, String> {
    runtime_at(
        &env::var_os("XDG_RUNTIME_DIR").unwrap_or_default(),
        unsafe { getuid() },
    )
}
pub fn xdg_path_at(state: bool, base: &OsStr, home: &OsStr) -> Result<PathBuf, String> {
    let p = if Path::new(base).is_absolute() {
        PathBuf::from(base)
    } else {
        if !Path::new(home).is_absolute() {
            return Err("Set HOME or XDG config and state directories".into());
        }
        join_bytes(
            Path::new(home),
            if state { b".local/state" } else { b".config" },
        )
    };
    Ok(join_bytes(
        &p,
        if state {
            b"glyphfall/playlist.json"
        } else {
            b"glyphfall/config.json"
        },
    ))
}
pub fn xdg_path(state: bool) -> Result<PathBuf, String> {
    let key = if state {
        "XDG_STATE_HOME"
    } else {
        "XDG_CONFIG_HOME"
    };
    xdg_path_at(
        state,
        &env::var_os(key).unwrap_or_default(),
        &env::var_os("HOME").unwrap_or_default(),
    )
}
fn address(path: &Path) -> Result<Address, String> {
    let raw = path.as_os_str().as_bytes();
    if raw.len() >= 108 {
        return Err("Runtime path too long".into());
    }
    let mut a = Address {
        family: AF_UNIX as u16,
        path: [0; 108],
    };
    a.path[..raw.len()].copy_from_slice(raw);
    Ok(a)
}
fn error(op: &str) -> String {
    let e = io::Error::last_os_error().raw_os_error().unwrap_or(5);
    let text = unsafe { CStr::from_ptr(strerror(e)) }.to_string_lossy();
    format!("{op}: {text}")
}
pub struct Client(OwnedFd);
impl Client {
    pub fn open(nonblocking: bool) -> Result<Self, String> {
        let path = runtime()?;
        let addr = address(&path)?;
        let raw = unsafe {
            socket(
                AF_UNIX,
                SOCK_SEQPACKET | CLOEXEC | if nonblocking { NONBLOCK } else { 0 },
                0,
            )
        };
        if raw < 0 {
            return Err(error("Create client"));
        }
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        if unsafe {
            connect(
                raw,
                (&addr as *const Address).cast(),
                std::mem::size_of::<Address>() as u32,
            )
        } != 0
        {
            return Err(error(&format!(
                "Cannot reach {}. Start glyphfall daemon",
                path.display()
            )));
        }
        Ok(Self(fd))
    }
    pub fn request(&self, body: &[u8]) -> Result<Vec<u8>, String> {
        request_via(self, body)
    }
}
pub trait PacketIo {
    fn send_packet(&self, bytes: &[u8]);
    fn poll_readable(&self, timeout_ms: i32) -> i32;
    fn recv_packet(&self, dst: &mut [u8]) -> Result<usize, String>;
}
impl PacketIo for Client {
    fn send_packet(&self, bytes: &[u8]) {
        unsafe {
            send(
                self.0.as_raw_fd(),
                bytes.as_ptr().cast(),
                bytes.len(),
                0x4000,
            );
        }
    }
    fn poll_readable(&self, timeout_ms: i32) -> i32 {
        let mut fd = PollFd {
            fd: self.0.as_raw_fd(),
            events: 1,
            revents: 0,
        };
        unsafe { poll(&mut fd, 1, timeout_ms) }
    }
    fn recv_packet(&self, dst: &mut [u8]) -> Result<usize, String> {
        let n = unsafe { recv(self.0.as_raw_fd(), dst.as_mut_ptr().cast(), dst.len(), 0x20) };
        if n < 0 {
            Err(error("Read control packet"))
        } else {
            Ok(n as usize)
        }
    }
}
/// Already serialized envelope; preserves original reply-size replacement and read timeout.
pub fn request_via(io: &impl PacketIo, body: &[u8]) -> Result<Vec<u8>, String> {
    send_bounded(io, body);
    if io.poll_readable(30000) <= 0 {
        return Err("No response in 30 s. Check glyphfall status".into());
    }
    receive(io)
}
fn send_bounded(io: &impl PacketIo, body: &[u8]) {
    io.send_packet(if body.len() > LIMIT {
        br#"{"error":"Reply exceeds 64 KiB"}"#
    } else {
        body
    });
}
fn receive(io: &impl PacketIo) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; LIMIT];
    let len = io.recv_packet(&mut buf)?;
    match len {
        1..=LIMIT => {}
        _ => return Err("Empty or oversized control packet".into()),
    };
    buf.truncate(len);
    Ok(buf)
}
pub fn address_length_check(path: &OsStr) -> Result<(), String> {
    address(Path::new(path)).map(|_| ())
}
