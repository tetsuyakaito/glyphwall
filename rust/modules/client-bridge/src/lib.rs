// SPDX-License-Identifier: GPL-3.0-or-later
//! Parsed CLI -> native Linux transport -> parsed status/command result.
use glyphfall_linux_transport::{request_via, PacketIo};
use glyphfall_wire::{
    decode_packet, encode_error, encode_request, frame_serialized_reply, request_arguments,
    require_client_command, Transport,
};
use glyphwall_cli::{control_arguments, CliError};
use glyphwall_settings::Options;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Quiet,
    Status { data: Value, compact: bool },
}

/// Run the client after CLI parsing and resource-root resolution (src/main.cpp).
/// Open the socket before path forwarding, as in the original Linux client.
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
pub fn execute(options: &Options) -> Result<Reply, CliError> {
    let sock = glyphfall_linux_transport::Client::open(false).map_err(CliError::Runtime)?;
    with_peer(options, &sock, glyphwall_cli::absolute_utf8)
}

/// The peer can be substituted to test the real cross-crate envelope without
/// native socket access. Raw syntax diagnostic parity is bounded by the codec.
pub fn with_peer(
    options: &Options,
    peer: &impl PacketIo,
    absolute: impl Fn(&str) -> Result<String, CliError>,
) -> Result<Reply, CliError> {
    let fields = options
        .values
        .as_object()
        .ok_or_else(|| CliError::Invalid("Expected parsed options object".into()))?;
    let args = control_arguments(
        &options.command,
        fields
            .iter()
            .map(|(k, v)| {
                Ok((
                    k.as_str(),
                    v.as_str()
                        .ok_or_else(|| CliError::Runtime(type_error_for_string(v)))?,
                ))
            })
            .collect::<Result<Vec<_>, CliError>>()?,
        &options.paths,
        absolute,
    )?;
    let req = encode_request(Transport::LinuxSeqpacket, &args).map_err(CliError::Runtime)?;
    let datagram = request_via(peer, &req).map_err(CliError::Runtime)?;
    let data = decode_packet(Transport::LinuxSeqpacket, &datagram).map_err(CliError::Runtime)?;
    if let Some(error) = data.get("error") {
        let message = match error {
            Value::String(s) => s.split('\0').next().unwrap_or("").to_owned(),
            other => type_error_for_string(other),
        };
        return Err(CliError::Runtime(message));
    }
    Ok(if options.command == "status" {
        Reply::Status {
            data,
            compact: options.has("json"),
        }
    } else {
        Reply::Quiet
    })
}

fn type_error_for_string(value: &Value) -> String {
    let kind = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
        Value::String(_) => "string",
    };
    format!("[json.exception.type_error.302] type must be string, but is {kind}")
}

/// Deserialize one received command and run the same option checks as local CLI.
/// Transport and syntax handling are inherited from the bounded v1 wire codec.
pub fn decode_command(transport: Transport, request: &[u8]) -> Result<Options, String> {
    let message = decode_packet(transport, request)?;
    let args = request_arguments(&message)?;
    let options = Options::parse_for(&args, transport == Transport::WindowsMessagePipe)?;
    require_client_command(&options.command)?;
    Ok(options)
}

/// Dispatch one message and return a native peer reply. The callback returns
/// already serialized success JSON, so its status lexical format is explicit.
pub fn dispatch_packet(
    transport: Transport,
    request: &[u8],
    dispatch: impl FnOnce(Options) -> Result<Vec<u8>, String>,
) -> Vec<u8> {
    match decode_command(transport, request).and_then(dispatch) {
        Ok(bytes) => frame_serialized_reply(bytes),
        Err(error) => encode_error(&error),
    }
}
