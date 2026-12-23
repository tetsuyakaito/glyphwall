// SPDX-License-Identifier: GPL-3.0-or-later
//! Synchronous request wrapper for the QtConcurrent picker worker.
use core::ffi::c_void;

pub const ABI_OK: i32 = 0;
pub const ABI_BAD_ARGUMENTS: i32 = 1;
pub const ABI_PANIC: i32 = 2;
pub const RESPONSE_JSON: u32 = 0;
pub const RESPONSE_SYSTEM: u32 = 1;
pub const RESPONSE_MESSAGE: u32 = 2;

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Bytes {
    pub ptr: *const u8,
    pub len: usize,
}

impl Bytes {
    fn from_slice(bytes: &[u8]) -> Self {
        Self {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        }
    }
}

pub type Receive = unsafe extern "C" fn(context: *mut c_void, kind: u32, code: u32, value: Bytes);

enum Reply {
    Json(Vec<u8>),
    System { code: u32, action: String },
    Message(String),
}

unsafe fn with_request(
    argc: usize,
    argv: *const Bytes,
    timeout_ms: u32,
    ctx: *mut c_void,
    receive: Option<Receive>,
    request: impl FnOnce(&[String], u32) -> Reply,
) -> i32 {
    let Some(receive) = receive else {
        return ABI_BAD_ARGUMENTS;
    };
    if argc == 0
        || argc > (isize::MAX as usize / size_of::<Bytes>())
        || argv.is_null()
        || !argv.is_aligned()
    {
        return ABI_BAD_ARGUMENTS;
    }
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Option<Reply> {
        // Foreign caller promises that the array and each referenced byte span
        // stay live and immutable until we return. The shape checks cannot
        // validate whether arbitrary non-null addresses are actually readable.
        let argv = unsafe { std::slice::from_raw_parts(argv, argc) };
        let mut args = Vec::new();
        for item in argv {
            let bytes = if item.len == 0 {
                &[][..]
            } else {
                if item.ptr.is_null() || item.len > isize::MAX as usize {
                    return None;
                }
                unsafe { std::slice::from_raw_parts(item.ptr, item.len) }
            };
            args.push(std::str::from_utf8(bytes).ok()?.to_owned());
        }
        Some(request(&args, timeout_ms))
    }));
    let (kind, code, payload) = match out {
        Ok(Some(Reply::Json(bytes))) => (RESPONSE_JSON, 0, bytes),
        Ok(Some(Reply::System { code, action })) => (RESPONSE_SYSTEM, code, action.into_bytes()),
        Ok(Some(Reply::Message(message))) => (RESPONSE_MESSAGE, 0, message.into_bytes()),
        Ok(None) => return ABI_BAD_ARGUMENTS,
        Err(_) => return ABI_PANIC,
    };
    // Borrowed output is valid for this callback only, and no callback crosses
    // threads. The callback must copy needed data and must never unwind.
    unsafe { receive(ctx, kind, code, Bytes::from_slice(&payload)) };
    ABI_OK
}

/// Call one Windows message-pipe request. It never starts a daemon.
///
/// # Safety
/// argv points to argc readable, aligned Bytes, with readable spans of the
/// stated lengths. None may be invalidated before return. receive is a
/// non-unwinding C function pointer and ctx must meet its own contract.
#[cfg(windows)]
#[no_mangle]
pub unsafe extern "C" fn glyphfall_picker_windows_request(
    argc: usize,
    argv: *const Bytes,
    timeout_ms: u32,
    ctx: *mut c_void,
    receive: Option<Receive>,
) -> i32 {
    use crate::win_client::{request, RequestError};
    // The unchanged picker selects 1500/8000 ms; no fresh timeout per step.
    unsafe {
        with_request(
            argc,
            argv,
            timeout_ms,
            ctx,
            receive,
            |args, timeout| match request(args, timeout) {
                Ok(value) => match serde_json::to_vec(&value) {
                    Ok(body) => Reply::Json(body),
                    Err(e) => Reply::Message(e.to_string()),
                },
                Err(RequestError::Transport(e)) => match e.code {
                    Some(code) => Reply::System {
                        code,
                        action: e.action.to_owned(),
                    },
                    None => Reply::Message(e.action.to_owned()),
                },
                Err(RequestError::Wire(e)) => Reply::Message(e),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Output {
        seen: usize,
        kind: u32,
        code: u32,
        bytes: Vec<u8>,
    }
    unsafe extern "C" fn copy(ctx: *mut c_void, kind: u32, code: u32, value: Bytes) {
        let out = unsafe { &mut *(ctx.cast::<Output>()) };
        out.seen += 1;
        out.kind = kind;
        out.code = code;
        out.bytes
            .extend_from_slice(unsafe { std::slice::from_raw_parts(value.ptr, value.len) });
    }
    fn call(
        args: &[Bytes],
        timeout: u32,
        req: impl FnOnce(&[String], u32) -> Reply,
    ) -> (i32, Output) {
        let mut out = Output::default();
        let rc = unsafe {
            with_request(
                args.len(),
                args.as_ptr(),
                timeout,
                (&mut out as *mut Output).cast(),
                Some(copy),
                req,
            )
        };
        (rc, out)
    }
    #[test]
    fn unicode_and_exact_timeout_to_transport() {
        let args = [
            Bytes::from_slice(b"set"),
            Bytes::from_slice("C:/壁紙/🚀.png".as_bytes()),
        ];
        let (rc, out) = call(&args, 8000, |a, t| {
            assert_eq!(a, ["set", "C:/壁紙/🚀.png"]);
            assert_eq!(t, 8000);
            Reply::Json(br#"{"ok":true}"#.to_vec())
        });
        assert_eq!(
            (rc, out.seen, out.kind, out.code),
            (ABI_OK, 1, RESPONSE_JSON, 0)
        );
        assert_eq!(out.bytes, br#"{"ok":true}"#);
    }
    #[test]
    fn raw_win32_error_codes_preserved() {
        for code in [2, 5, 1460] {
            let (rc, out) = call(&[Bytes::from_slice(b"status")], 1500, |_, _| {
                Reply::System {
                    code,
                    action: "Read control packet".into(),
                }
            });
            assert_eq!(
                (rc, out.seen, out.kind, out.code),
                (ABI_OK, 1, RESPONSE_SYSTEM, code)
            );
            assert_eq!(out.bytes, b"Read control packet");
        }
    }
    #[test]
    fn raw_message_not_mistaken_for_system_error() {
        let (rc, out) = call(&[Bytes::from_slice(b"status")], 1500, |_, _| {
            Reply::Message("2".into())
        });
        assert_eq!(
            (rc, out.seen, out.kind, out.code),
            (ABI_OK, 1, RESPONSE_MESSAGE, 0)
        );
        assert_eq!(out.bytes, b"2");
    }
    #[test]
    fn panic_and_bad_input_do_not_call_foreign_callback() {
        let (rc, out) = call(&[Bytes::from_slice(b"status")], 1500, |_, _| {
            panic!("mock transport panic")
        });
        assert_eq!((rc, out.seen), (ABI_PANIC, 0));
        for args in [
            vec![],
            vec![Bytes::from_slice(b"\xff")],
            vec![Bytes {
                ptr: std::ptr::null(),
                len: 1,
            }],
        ] {
            let (rc, out) = call(&args, 1500, |_, _| {
                panic!("invalid input reached transport")
            });
            assert_eq!((rc, out.seen), (ABI_BAD_ARGUMENTS, 0));
        }
    }
}
