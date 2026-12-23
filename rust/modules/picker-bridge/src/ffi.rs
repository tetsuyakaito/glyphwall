// SPDX-License-Identifier: GPL-3.0-or-later
use super::{native::Native, Event, Exchange, Reply};
use std::{ffi::c_void, os::unix::ffi::OsStringExt, panic::{catch_unwind, AssertUnwindSafe}, ptr, slice};

fn boxed(bytes: Vec<u8>, len: &mut usize) -> *mut u8 {
    let bytes = bytes.into_boxed_slice();
    *len = bytes.len();
    Box::into_raw(bytes).cast()
}
unsafe fn bytes<'a>(raw: *const u8, len: usize) -> Option<&'a [u8]> {
    (!raw.is_null() && len <= isize::MAX as usize).then(|| slice::from_raw_parts(raw, len))
}
fn owned(run: Exchange) -> *mut c_void {
    Box::into_raw(Box::new(run)).cast()
}
#[no_mangle]
pub unsafe extern "C" fn gf_picker_wire_start(input: *const u8, len: usize) -> *mut c_void {
    catch_unwind(|| {
        let args = bytes(input, len).and_then(|b| serde_json::from_slice::<Vec<String>>(b).ok());
        args.map_or(ptr::null_mut(), |args| {
            owned(Exchange::start(&args, Native::open))
        })
    })
    .unwrap_or(ptr::null_mut())
}
#[no_mangle]
pub unsafe extern "C" fn gf_picker_wire_plan(
    session: *mut c_void,
    fd: *mut i32,
    timeout: *mut i32,
) -> i32 {
    let Some(ex) = session.cast::<Exchange>().as_ref() else {
        return -1;
    };
    if fd.is_null() || timeout.is_null() {
        return -1;
    }
    *fd = ex.fd().unwrap_or(-1);
    *timeout = ex.timeout();
    i32::from(ex.waiting())
}
#[no_mangle]
pub unsafe extern "C" fn gf_picker_wire_event(
    session: *mut c_void,
    event: i32,
    out_len: *mut usize,
) -> *mut u8 {
    if out_len.is_null() {
        return ptr::null_mut();
    }
    *out_len = 0;
    let Some(ex) = session.cast::<Exchange>().as_mut() else {
        return ptr::null_mut();
    };
    let event = match event {
        0 => Event::Start,
        1 => Event::Readable,
        2 => Event::Deadline,
        _ => return ptr::null_mut(),
    };
    catch_unwind(AssertUnwindSafe(|| {
        ex.advance(event)
            .and_then(|r| serde_json::to_vec(&r).ok())
            .map_or(ptr::null_mut(), |x| boxed(x, &mut *out_len))
    }))
    .unwrap_or_else(|_| {
        let fallback = Reply {
            error: "Rust picker control exchange failed.".into(),
            ..Reply::default()
        };
        serde_json::to_vec(&fallback)
            .ok()
            .map_or(ptr::null_mut(), |x| boxed(x, &mut *out_len))
    })
}
#[no_mangle]
pub unsafe extern "C" fn gf_picker_wire_drop(session: *mut c_void) {
    if !session.is_null() {
        drop(Box::from_raw(session.cast::<Exchange>()));
    }
}
#[no_mangle]
pub unsafe extern "C" fn gf_picker_wire_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr::slice_from_raw_parts_mut(ptr, len)));
    }
}
#[no_mangle]
pub unsafe extern "C" fn gf_picker_wire_xdg_path(
    state: i32,
    len: *mut usize,
    is_error: *mut i32,
) -> *mut u8 {
    if len.is_null() || is_error.is_null() {
        return ptr::null_mut();
    }
    *len = 0;
    *is_error = 0;
    let result = catch_unwind(|| glyphfall_linux_transport::xdg_path(state != 0))
        .unwrap_or_else(|_| Err("Rust picker path resolution failed.".into()));
    match result {
        Ok(p) => boxed(p.into_os_string().into_vec(), &mut *len),
        Err(e) => {
            *is_error = 1;
            boxed(e.into_bytes(), &mut *len)
        }
    }
}

#[cfg(feature = "mock")]
mod fake {
    use super::*;
    use crate::{OpenError, Peer};
    use serde::Deserialize;
    #[derive(Deserialize)]
    struct Config {
        args: Vec<String>,
        #[serde(default)]
        data: String,
        #[serde(default)]
        fail_read: Option<String>,
        #[serde(default)]
        open_error: Option<String>,
        #[serde(default)]
        absent: bool,
        #[serde(default)]
        fail_send: bool,
        #[serde(default)]
        reported_size: Option<usize>,
    }
    impl Peer for Config {
        fn fd(&self) -> Option<i32> {
            None
        }
        fn send(&mut self, packet: &[u8]) -> Option<usize> {
            if self.fail_send {
                None
            } else {
                Some(packet.len())
            }
        }
        fn receive(&mut self, packet: &mut [u8]) -> Result<usize, String> {
            if let Some(e) = &self.fail_read {
                return Err(e.clone());
            }
            let len = self.data.len().min(packet.len());
            packet[..len].copy_from_slice(&self.data.as_bytes()[..len]);
            Ok(self.reported_size.unwrap_or(self.data.len()))
        }
    }
    #[no_mangle]
    pub unsafe extern "C" fn gf_picker_wire_start_mock(
        input: *const u8,
        len: usize,
    ) -> *mut c_void {
        catch_unwind(|| {
            let req = bytes(input, len).and_then(|b| serde_json::from_slice::<Config>(b).ok());
            req.map_or(ptr::null_mut(), |mut c| {
                let args = std::mem::take(&mut c.args);
                owned(Exchange::start(&args, || {
                    if let Some(message) = c.open_error.take() {
                        Err(OpenError {
                            message,
                            absent: c.absent,
                        })
                    } else {
                        Ok(Box::new(c))
                    }
                }))
            })
        })
        .unwrap_or(ptr::null_mut())
    }
}
