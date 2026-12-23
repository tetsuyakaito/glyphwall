// SPDX-License-Identifier: GPL-3.0-or-later
//! One deferred Linux Qt picker v1 exchange; C++ is only the notifier/timer adapter.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
use glyphfall_wire::{decode_packet, Transport, MAX_PACKET};
use serde::Serialize;
use serde_json::{json, Value};
mod ffi;
pub mod native;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Reply {
    pub data: Value,
    pub error: String,
    pub absent: bool,
    pub timeout: bool,
}
impl Reply {
    fn failure(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            ..Self::default()
        }
    }
}

#[derive(Debug)]
pub struct OpenError {
    pub message: String,
    /// ENOENT from connect(), not runtime validation, socket() or a peer reply.
    pub absent: bool,
}

pub trait Peer {
    fn fd(&self) -> Option<i32>;
    fn send(&mut self, packet: &[u8]) -> Option<usize>;
    fn receive(&mut self, packet: &mut [u8]) -> Result<usize, String>;
}
pub fn request_packet(args: &[String]) -> Result<Vec<u8>, String> {
    // Unlike the CLI client, the picker rejects oversized requests (never substitutes an error packet).
    let bytes = serde_json::to_vec(&json!({"args":args,"version":1})).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_PACKET {
        return Err("Cannot send Glyphfall control packet.".into());
    }
    Ok(bytes)
}
pub fn timeout_ms(args: &[String]) -> i32 {
    if args.first().is_some_and(|s| s == "status") {
        1500
    } else {
        8000
    }
}
pub fn decode_reply(packet: &[u8]) -> Reply {
    let data = match decode_packet(Transport::LinuxSeqpacket, packet) {
        Ok(v) => v,
        Err(e) => return Reply::failure(e),
    };
    if !data.is_object() {
        return Reply {
            data,
            error: "Malformed daemon reply.".into(),
            ..Reply::default()
        };
    }
    let error = match data.get("error") {
        None => String::new(),
        Some(Value::String(s)) => s.to_owned(),
        Some(v) => {
            let got = match v {
                Value::Null => "null",
                Value::Bool(_) => "boolean",
                Value::Number(_) => "number",
                Value::Array(_) => "array",
                Value::Object(_) => "object",
                Value::String(_) => unreachable!(),
            };
            format!("[json.exception.type_error.302] type must be string, but is {got}")
        }
    };
    Reply {
        data,
        error,
        ..Reply::default()
    }
}
enum Stage {
    Immediate(Reply),
    Waiting(Box<dyn Peer>),
    Done,
}
pub struct Exchange {
    stage: Stage,
    timeout: i32,
}
#[derive(Copy, Clone)]
pub enum Event {
    Start,
    Readable,
    Deadline,
}
impl Exchange {
    // Must be called from the already-deferred event reactor callback.
    pub fn start(args: &[String], open: impl FnOnce() -> Result<Box<dyn Peer>, OpenError>) -> Self {
        let stage = match open() {
            Err(err) => Stage::Immediate(Reply {
                error: err.message,
                absent: err.absent,
                ..Reply::default()
            }),
            Ok(mut peer) => match request_packet(args) {
                Err(e) => Stage::Immediate(Reply::failure(e)),
                Ok(packet) if peer.send(&packet) == Some(packet.len()) => Stage::Waiting(peer),
                Ok(_) => Stage::Immediate(Reply::failure("Cannot send Glyphfall control packet.")),
            },
        };
        Self {
            stage,
            timeout: timeout_ms(args),
        }
    }
    pub fn timeout(&self) -> i32 {
        self.timeout
    }
    pub fn fd(&self) -> Option<i32> {
        if let Stage::Waiting(peer) = &self.stage {
            peer.fd()
        } else {
            None
        }
    }
    pub fn waiting(&self) -> bool {
        matches!(self.stage, Stage::Waiting(_))
    }
    pub fn advance(&mut self, event: Event) -> Option<Reply> {
        match (std::mem::replace(&mut self.stage, Stage::Done), event) {
            (Stage::Immediate(reply), _) => Some(reply),
            (Stage::Waiting(_), Event::Deadline) => Some(Reply {
                error: "Daemon timed out.".into(),
                timeout: true,
                ..Reply::default()
            }),
            (Stage::Waiting(mut peer), Event::Readable) => {
                let mut buf = vec![0; MAX_PACKET];
                let reply = match peer.receive(&mut buf) {
                    Ok(n @ 1..=MAX_PACKET) => decode_reply(&buf[..n]),
                    Ok(_) => Reply::failure("Empty or oversized control packet"),
                    Err(err) => Reply::failure(err),
                };
                Some(reply)
            }
            (stage, _) => {
                self.stage = stage;
                None
            }
        }
    }
}
