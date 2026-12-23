// SPDX-License-Identifier: GPL-3.0-or-later
//! Socket-independent parts of Glyphfall v1 local control protocol. A message is
//! one OS packet, not a line, a byte stream, or a length-prefixed frame.
use serde_json::{Value, json};

pub const MAX_PACKET: usize = 65_536;
pub const REPLY_TOO_LARGE: &[u8] = br#"{"error":"Reply exceeds 64 KiB"}"#;

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Transport { LinuxSeqpacket, WindowsMessagePipe }

/// Takes already normalized arguments, *not* the raw command line.
pub fn encode_request(transport: Transport, args: &[String]) -> Result<Vec<u8>, String> {
    // Explicit member order: original nlohmann map serializes args before version.
    let mut body = br#"{"args":"#.to_vec();
    serde_json::to_writer(&mut body, args).map_err(|e| e.to_string())?;
    body.extend_from_slice(br#","version":1}"#);
    if body.len() > MAX_PACKET && transport == Transport::WindowsMessagePipe {
        return Err("Control packet exceeds 64 KiB".into());
    }
    // Linux sends client requests through Peer::reply as well as daemon replies.
    Ok(frame_serialized_reply(body))
}

/// Apply the size rule *after* JSON serialization; the transport writes the
/// returned bytes exactly, with no trailing newline or NUL.
pub fn frame_serialized_reply(body: Vec<u8>) -> Vec<u8> {
    if body.len() > MAX_PACKET { REPLY_TOO_LARGE.to_vec() } else { body }
}

pub fn encode_error(message: &str) -> Vec<u8> {
    frame_serialized_reply(serde_json::to_vec(&json!({"error":message})).unwrap())
}

/// Decode the JSON from one complete OS message, rejecting oversized data.
/// Distinguish truncation in the native transport when the syscall indicates it.
/// Syntax diagnostic text comes from serde; protocol/shape errors use upstream wording.
pub fn decode_packet(transport: Transport, packet: &[u8]) -> Result<Value, String> {
    if packet.is_empty() || packet.len() > MAX_PACKET {
        return Err(match transport {
            Transport::LinuxSeqpacket => "Empty or oversized control packet",
            Transport::WindowsMessagePipe => "Empty, incomplete or oversized control packet",
        }.into());
    }
    let bytes = packet.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(packet);
    let bytes = match bytes.iter().position(|b| *b == 0) { Some(n) => &bytes[..n], None => bytes };
    // The C++ Windows parser checks callback depth for start, key and primitive
    // events, including duplicate object members before they are overwritten.
    if transport == Transport::WindowsMessagePipe { validate_windows_depth(bytes)?; }
    let obj: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if transport == Transport::WindowsMessagePipe && !obj.is_object() {
        return Err("Expected a control object".into());
    }
    Ok(obj)
}

fn validate_windows_depth(bytes: &[u8]) -> Result<(), String> {
    let (mut quoted, mut escaped, mut depth) = (false, false, 0usize);
    for &b in bytes {
        if quoted {
            if escaped { escaped = false; } else if b == b'\\' { escaped = true; }
            else if b == b'"' { quoted = false; }
            continue;
        }
        match b {
            b'}' | b']' => { depth = depth.saturating_sub(1); },
            b',' | b':' | b' ' | b'\t' | b'\r' | b'\n' => {},
            b => {
                if depth > 16 { return Err("Control packet too deeply nested".into()); }
                match b { b'{' | b'[' => depth += 1, b'"' => quoted = true, _ => {} }
            }
        }
    }
    Ok(())
}

fn kind(j: &Value) -> &'static str {
    match j { Value::Null => "null", Value::Bool(_) => "boolean", Value::Number(_) => "number",
              Value::String(_) => "string", Value::Array(_) => "array", Value::Object(_) => "object" }
}
fn wrong_kind(expected: &str, j: &Value) -> String {
    format!("[json.exception.type_error.302] type must be {expected}, but is {}", kind(j))
}

/// Unwrap the protocol before calling the ordinary CLI Options parser.
pub fn request_arguments(packet: &Value) -> Result<Vec<String>, String> {
    let object = packet.as_object().ok_or_else(|| format!(
        "[json.exception.type_error.304] cannot use at() with {}", kind(packet)))?;
    let field = |key| object.get(key).ok_or_else(|| format!("[json.exception.out_of_range.403] key '{key}' not found"));
    if field("version")?.as_f64() != Some(1.0) { return Err("Unsupported protocol".into()); }
    let args = field("args")?;
    args.as_array().ok_or_else(|| wrong_kind("array", args))?.iter()
        .map(|s| s.as_str().map(str::to_owned).ok_or_else(|| wrong_kind("string", s))).collect()
}

/// Call *after* CLI validation, so malformed daemon/capture options get the
/// same diagnostic as the ordinary CLI prior to the client-only check.
pub fn require_client_command(parsed_command: &str) -> Result<(), String> {
    if matches!(parsed_command, "capture" | "daemon") { Err("Not a client command".into()) }
    else { Ok(()) }
}

pub mod win_policy;
#[cfg(any(windows, test))]
mod win_scope;
#[cfg(windows)]
pub mod win_client;

pub mod win_listener_policy;
#[cfg(windows)]
pub mod win_listener;

#[cfg(any(windows, test))]
pub mod picker_abi;
