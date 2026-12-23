// SPDX-License-Identifier: GPL-3.0-or-later
//! Exercise the actual C ABI without Qt; the native oracle separately drives the real C++ view.
use glyphfall_performance_model::{
    gf_performance_release_v1, gf_performance_resolve_v1, Bytes, Output, View,
};
use serde_json::{json, Value};
use std::{ffi::c_void, ptr, slice, str};
type N = *const c_void;
unsafe fn node<'a>(n: N) -> &'a Value {
    &*(n as *const Value)
}
unsafe extern "C" fn kind(n: N) -> u32 {
    match node(n) {
        Value::Null => 0,
        Value::Bool(false) => 1,
        Value::Bool(true) => 2,
        Value::Number(v) if v.is_i64() || v.is_u64() => 3,
        Value::Number(_) => 4,
        Value::String(_) => 5,
        Value::Array(_) => 6,
        Value::Object(_) => 7,
    }
}
unsafe extern "C" fn field(n: N, p: *const u8, len: usize) -> N {
    let key = str::from_utf8(slice::from_raw_parts(p, len)).unwrap();
    node(n)
        .get(key)
        .map_or(ptr::null(), |v| (v as *const Value).cast())
}
unsafe extern "C" fn at(n: N, i: usize) -> N {
    (&node(n)[i] as *const Value).cast()
}
unsafe extern "C" fn len(n: N) -> usize {
    node(n).as_array().unwrap().len()
}
unsafe extern "C" fn integer(n: N) -> i64 {
    node(n).as_i64().unwrap_or(i64::MAX)
}
unsafe extern "C" fn string(n: N) -> Bytes {
    let s = node(n).as_str().unwrap();
    Bytes {
        data: s.as_ptr(),
        size: s.len(),
    }
}
fn run(v: &Value, mode: u32) -> (i32, String) {
    unsafe {
        let view = View {
            kind,
            field,
            at,
            len,
            integer,
            string,
        };
        let mut out = Output {
            data: ptr::null_mut(),
            size: 0,
        };
        let code = gf_performance_resolve_v1(&view, (v as *const Value).cast(), mode, &mut out);
        let text = if out.size == 0 {
            String::new()
        } else {
            str::from_utf8(slice::from_raw_parts(out.data, out.size))
                .unwrap()
                .to_owned()
        };
        gf_performance_release_v1(out);
        (code, text)
    }
}
#[test]
fn load_patches_only_missing_defaults() {
    let (code, text) = run(&json!({"battery":2,"extra":{"deep":[true]}}), 1);
    let patch: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(code, 0);
    assert_eq!(patch["fullscreen"], 1);
    assert_eq!(patch["rules"], json!([]));
    assert_eq!(patch.as_object().unwrap().len(), 7);
    assert!(patch.get("battery").is_none() && patch.get("extra").is_none());
}
#[test]
fn missing_is_not_null_and_save_returns_no_bytes() {
    assert_eq!(run(&json!({"extra":null}), 0), (0, String::new()));
    assert_eq!(
        run(&json!({"battery":null}), 0),
        (1, "Invalid performance preference".into())
    );
    assert_eq!(
        run(&json!({"batteryFps":u64::MAX}), 0),
        (1, "Invalid performance preference".into())
    );
}
#[test]
fn root_type_and_validation_precedence() {
    assert_eq!(
        run(&json!([]), 1),
        (
            1,
            "[json.exception.type_error.312] cannot use update() with array".into()
        )
    );
    assert_eq!(
        run(&json!({"saver":4,"rules":[{}]}), 1),
        (1, "Invalid performance preference".into())
    );
    assert_eq!(
        run(&json!({"rules":[{}]}), 0),
        (
            1,
            "[json.exception.out_of_range.403] key 'path' not found".into()
        )
    );
}
#[test]
fn application_rule_limits_and_null_bytes() {
    let good = json!({"path":"日本.exe","when":3,"action":1,"enabled":true,"filenameOnly":false,"custom":{"a":true}});
    assert_eq!(
        run(&json!({"rules":vec![good.clone();128]}), 0),
        (0, String::new())
    );
    assert_eq!(
        run(&json!({"rules":vec![good.clone();129]}), 0),
        (1, "Expected up to 128 application rules".into())
    );
    let mut bad = good;
    bad["path"] = json!("x\0y");
    assert_eq!(
        run(&json!({"rules":[bad]}), 0),
        (1, "Invalid application path".into())
    );
}
