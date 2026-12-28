// SPDX-License-Identifier: GPL-3.0-or-later
use super::{receive, request_via, send_bounded, PacketIo};
#[path = "listener.rs"]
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
impl PacketIo for Client {
    fn send_packet(&self, bytes: &[u8]) -> Result<usize, String> {
        let sent = unsafe {
            send(
                self.0.as_raw_fd(),
                bytes.as_ptr().cast(),
                bytes.len(),
                0x4000,
            )
        };
        if sent < 0 {
            Err(error("Write control packet"))
        } else {
            Ok(sent as usize)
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
pub fn address_length_check(path: &OsStr) -> Result<(), String> {
    address(Path::new(path)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Client, Client) {
        extern "C" {
            fn socketpair(domain: c_int, kind: c_int, protocol: c_int, fds: *mut c_int) -> c_int;
        }
        let mut fds = [-1; 2];
        // On success socketpair initializes exactly two independently owned descriptors.
        assert_eq!(
            unsafe { socketpair(AF_UNIX, SOCK_SEQPACKET | CLOEXEC, 0, fds.as_mut_ptr()) },
            0
        );
        let [client, server] = fds.map(|fd| Client(unsafe { OwnedFd::from_raw_fd(fd) }));
        (client, server)
    }

    #[test]
    fn disconnected_peer_reports_write_error_without_sigpipe() {
        let (client, server) = pair();
        drop(server);
        let error = client.request(b"{}").unwrap_err();
        assert!(error.starts_with("Write control packet:"), "{error}");
    }

    #[test]
    fn real_seqpacket_round_trip_preserves_maximum_message() {
        let (client, server) = pair();
        let worker = std::thread::spawn(move || {
            assert_eq!(receive(&server).unwrap(), b"status");
            send_bounded(&server, &vec![42; crate::LIMIT]).unwrap();
        });
        assert_eq!(client.request(b"status").unwrap(), vec![42; crate::LIMIT]);
        worker.join().unwrap();
    }
}
