// SPDX-License-Identifier: GPL-3.0-or-later
//! Preference resolution behind the unchanged Qt model. Rust reads only policy fields
//! through an immutable view; unknown data never goes through a second JSON parser.
use glyphfall_policy_recovery::{parse_policy, policy_defaults};
use serde_json::{json, Value};
use std::{ffi::c_void, panic::catch_unwind, ptr, slice, str};
type Node = *const c_void;
#[repr(C)]
pub struct Bytes {
    pub data: *const u8,
    pub size: usize,
}
#[repr(C)]
pub struct Output {
    pub data: *mut u8,
    pub size: usize,
}
#[repr(C)]
pub struct View {
    pub kind: unsafe extern "C" fn(Node) -> u32,
    pub field: unsafe extern "C" fn(Node, *const u8, usize) -> Node,
    pub at: unsafe extern "C" fn(Node, usize) -> Node,
    pub len: unsafe extern "C" fn(Node) -> usize,
    pub integer: unsafe extern "C" fn(Node) -> i64,
    pub string: unsafe extern "C" fn(Node) -> Bytes,
}
const OBJECT: u32 = 7;
const ARRAY: u32 = 6;
impl View {
    unsafe fn member(&self, n: Node, k: &str) -> Node {
        (self.field)(n, k.as_ptr(), k.len())
    }
    // Containers in scalar positions retain type but do not copy their contents.
    // Floats are always rejected for integer policy options; overflowing unsigned
    // integers saturate to i64::MAX in the view and are also always rejected.
    unsafe fn scalar(&self, n: Node) -> Result<Value, String> {
        Ok(match (self.kind)(n) {
            0 => Value::Null,
            1 => json!(false),
            2 => json!(true),
            3 => json!((self.integer)(n)),
            4 => json!(0.5),
            5 => {
                let b = (self.string)(n);
                let s = if b.size == 0 {
                    ""
                } else {
                    str::from_utf8(slice::from_raw_parts(b.data, b.size))
                        .map_err(|e| e.to_string())?
                };
                json!(s)
            }
            ARRAY => json!([]),
            OBJECT => json!({}),
            _ => return Err("Invalid performance settings input.".into()),
        })
    }
    unsafe fn rules(&self, n: Node) -> Result<Value, String> {
        if (self.kind)(n) != ARRAY {
            return self.scalar(n);
        }
        let len = (self.len)(n);
        // Preserve validation order: an earlier invalid preference still wins.
        if len > 128 {
            return Ok(Value::Array(vec![Value::Null; 129]));
        }
        let mut out = Vec::with_capacity(len);
        for ix in 0..len {
            let r = (self.at)(n, ix);
            if (self.kind)(r) != OBJECT {
                out.push(self.scalar(r)?);
                continue;
            }
            let mut rule = json!({});
            for k in ["path", "filenameOnly", "enabled", "when", "action"] {
                let v = self.member(r, k);
                if !v.is_null() {
                    rule[k] = self.scalar(v)?;
                }
            }
            out.push(rule);
        }
        Ok(Value::Array(out))
    }
    unsafe fn resolve(&self, root: Node, merge: bool) -> Result<Vec<u8>, String> {
        if (self.kind)(root) != OBJECT {
            return Err(parse_policy(&self.scalar(root)?).expect_err("non-object policy"));
        }
        let defaults = policy_defaults();
        let mut patch = json!({});
        let mut view = json!({});
        for (k, v) in defaults.as_object().expect("policy defaults") {
            let node = self.member(root, k);
            if node.is_null() {
                if merge {
                    patch[k] = v.clone();
                }
            } else {
                view[k] = if k == "rules" {
                    self.rules(node)?
                } else {
                    self.scalar(node)?
                };
            }
        }
        parse_policy(&view)?;
        if merge {
            serde_json::to_vec(&patch).map_err(|e| e.to_string())
        } else {
            Ok(Vec::new())
        }
    }
}

/// A synchronous borrowed view. 0 success, 1 preference error, -1 invalid ABI.
/// # Safety
/// root and callback table must remain valid and immutable for this call; field
/// returns null for absent keys; at/field return stable borrowed nodes; string
/// returns UTF-8 for the call's lifetime. Callbacks must not throw or unwind.
/// Output is exclusive. Release nonempty output with this same library.
#[no_mangle]
pub unsafe extern "C" fn gf_performance_resolve_v1(
    view: *const View,
    root: Node,
    mode: u32,
    out: *mut Output,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    ptr::write(
        out,
        Output {
            data: ptr::null_mut(),
            size: 0,
        },
    );
    if view.is_null() || root.is_null() || mode > 1 {
        return -1;
    }
    let (rc, bytes) = match catch_unwind(|| (&*view).resolve(root, mode == 1)) {
        Ok(Ok(bytes)) => (0, bytes),
        Ok(Err(e)) => (1, e.into_bytes()),
        Err(_) => (1, b"Performance settings processing failed.".to_vec()),
    };
    if !bytes.is_empty() {
        let b = bytes.into_boxed_slice();
        let size = b.len();
        ptr::write(
            out,
            Output {
                data: Box::into_raw(b).cast::<u8>(),
                size,
            },
        );
    }
    rc
}
/// # Safety
/// Pass only the unmodified output of resolve, and release it exactly once.
#[no_mangle]
pub unsafe extern "C" fn gf_performance_release_v1(out: Output) {
    if !out.data.is_null() {
        drop(Box::from_raw(ptr::slice_from_raw_parts_mut(
            out.data, out.size,
        )))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn null_input_initializes_output() {
        unsafe {
            let mut out = Output {
                data: ptr::null_mut(),
                size: 9,
            };
            assert_eq!(
                gf_performance_resolve_v1(ptr::null(), ptr::null(), 0, &mut out),
                -1
            );
            assert_eq!(out.size, 0);
            assert!(out.data.is_null());
            gf_performance_release_v1(out);
        }
    }
}
