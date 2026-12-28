// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::mem::{size_of, MaybeUninit};

const O_RDWR: c_int = 2;
const O_CREAT: c_int = 0o100;
const O_NOFOLLOW: c_int = 0o400000;
const LOCK_EX: c_int = 2;
const LOCK_NB: c_int = 4;
const BACKLOG: c_int = 64;
const PRIVATE_MODE: c_uint = 0o600;
const S_IFMT: c_uint = 0o170000;
const S_IFSOCK: c_uint = 0o140000;

// Linux x86-64 LP64 libc stat layout. Rust doesn't inspect the trailing
// timestamp and size fields. tests/mock.c independently checks ABI offsets.
#[repr(C)]
struct Stat {
    dev: u64,
    ino: u64,
    _nlink: u64,
    mode: c_uint,
    uid: c_uint,
    _remaining: [u8; 112],
}
extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn flock(fd: c_int, operation: c_int) -> c_int;
    fn lstat(path: *const c_char, st: *mut Stat) -> c_int;
    fn unlink(path: *const c_char) -> c_int;
    fn bind(fd: c_int, addr: *const c_void, len: c_uint) -> c_int;
    fn chmod(path: *const c_char, mode: c_uint) -> c_int;
    fn listen(fd: c_int, backlog: c_int) -> c_int;
    fn accept4(fd: c_int, addr: *mut c_void, len: *mut c_uint, flags: c_int) -> c_int;
}

fn lookup(path: &CStr) -> Option<Stat> {
    let mut stat = MaybeUninit::<Stat>::zeroed();
    (unsafe { lstat(path.as_ptr(), stat.as_mut_ptr()) } == 0).then(|| unsafe { stat.assume_init() })
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SocketIdentity {
    dev: u64,
    ino: u64,
    uid: c_uint,
}
impl SocketIdentity {
    fn owned(st: Stat, uid: c_uint) -> Option<Self> {
        (st.mode & S_IFMT == S_IFSOCK && st.uid == uid).then_some(Self {
            dev: st.dev,
            ino: st.ino,
            uid,
        })
    }
}

struct BoundPath {
    path: CString,
    identity: SocketIdentity,
}
impl Drop for BoundPath {
    fn drop(&mut self) {
        // Only remove the node created by this listener. The runtime directory
        // must be private and the advisory lock remains held until afterwards.
        // This check does not protect against a hostile same-UID rename racing
        // lookup and unlink; C++ has no conditional filesystem unlink either.
        let same = lookup(&self.path).and_then(|st| SocketIdentity::owned(st, self.identity.uid))
            == Some(self.identity);
        if same {
            unsafe {
                unlink(self.path.as_ptr());
            }
        }
    }
}

/// A listening Linux Glyphfall control endpoint.
///
/// Prefer a single poll/event-loop thread for accepting. Errors that occur
/// after accepting are returned with the corresponding peer, so callers may
/// reply using the versioned wire error codec before dropping the peer.
pub enum Accepted {
    Empty,
    Packet { peer: ServerPeer, bytes: Vec<u8> },
    Error { peer: ServerPeer, message: String },
}

pub struct ServerPeer(Client);
impl ServerPeer {
    /// Send one already-serialized response. Oversized responses are replaced
    /// with the original compact error JSON. As in C++, send errors are ignored.
    pub fn reply(&self, body: &[u8]) {
        let _ = send_bounded(&self.0, body);
    }
}

pub struct Listener {
    // Drop the node while both the socket and advisory lock are still open.
    _bound: BoundPath,
    fd: OwnedFd,
    _lock: OwnedFd,
}
impl AsRawFd for Listener {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        self.fd.as_raw_fd()
    }
}
impl Listener {
    pub fn open() -> Result<Self, String> {
        let path = runtime()?;
        let path_text = path.display();
        let mut lock_path = path.as_os_str().as_bytes().to_vec();
        lock_path.extend_from_slice(b".lock");
        let lock_path = CString::new(lock_path).map_err(|_| PRIVATE.to_owned())?;
        let lock = unsafe {
            open(
                lock_path.as_ptr(),
                CLOEXEC | O_CREAT | O_RDWR | O_NOFOLLOW,
                PRIVATE_MODE,
            )
        };
        if lock < 0 {
            return Err(error("Cannot create runtime lock"));
        }
        let lock = unsafe { OwnedFd::from_raw_fd(lock) };
        if unsafe { flock(lock.as_raw_fd(), LOCK_EX | LOCK_NB) } < 0 {
            return Err(error("Another glyphfall daemon is running"));
        }
        let fd = unsafe { socket(AF_UNIX, SOCK_SEQPACKET | NONBLOCK | CLOEXEC, 0) };
        if fd < 0 {
            return Err(error("Create socket"));
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let addr = address(&path)?;
        let cpath = CString::new(path.as_os_str().as_bytes()).map_err(|_| PRIVATE.to_owned())?;
        let uid = unsafe { getuid() };
        if let Some(st) = lookup(&cpath) {
            if SocketIdentity::owned(st, uid).is_none() {
                return Err(format!("Refusing to replace {path_text}"));
            }
            unsafe {
                unlink(cpath.as_ptr());
            }
        }
        if unsafe {
            bind(
                fd.as_raw_fd(),
                (&addr as *const Address).cast(),
                size_of::<Address>() as c_uint,
            )
        } != 0
        {
            return Err(error(&format!("Bind {path_text}")));
        }
        let identity = lookup(&cpath)
            .and_then(|st| SocketIdentity::owned(st, uid))
            .ok_or_else(|| format!("Bound runtime socket changed: {path_text}"))?;
        let bound = BoundPath {
            path: cpath,
            identity,
        };
        if unsafe { chmod(bound.path.as_ptr(), PRIVATE_MODE) } != 0
            || unsafe { listen(fd.as_raw_fd(), BACKLOG) } != 0
        {
            return Err(error(&format!("Bind {path_text}")));
        }
        Ok(Self {
            _bound: bound,
            fd,
            _lock: lock,
        })
    }

    /// Accept at most one peer; wait at most 100 ms for its control packet.
    pub fn accept_one(&self) -> Accepted {
        let remote = unsafe {
            accept4(
                self.fd.as_raw_fd(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CLOEXEC | NONBLOCK,
            )
        };
        if remote < 0 {
            return Accepted::Empty;
        }
        let peer = ServerPeer(Client(unsafe { OwnedFd::from_raw_fd(remote) }));
        if peer.0.poll_readable(100) <= 0 {
            return Accepted::Error {
                peer,
                message: "Control request timed out".into(),
            };
        }
        match receive(&peer.0) {
            Ok(bytes) => Accepted::Packet { peer, bytes },
            Err(message) => Accepted::Error { peer, message },
        }
    }
}
