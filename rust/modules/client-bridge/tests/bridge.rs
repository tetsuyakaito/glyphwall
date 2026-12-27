// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_linux_client_bridge::{with_peer, Reply};
use glyphfall_linux_transport::PacketIo;
use glyphwall_cli::CliError;
use glyphwall_settings::Options;
use serde_json::json;
use std::cell::{Cell, RefCell};

#[derive(Default)]
struct Peer<'a> {
    bytes: &'a [u8],
    sent: RefCell<Vec<u8>>,
    timeout: Cell<i32>,
    poll_result: i32,
}
impl PacketIo for Peer<'_> {
    fn send_packet(&self, packet: &[u8]) -> Result<usize, String> {
        self.sent.replace(packet.to_vec());
        Ok(packet.len())
    }
    fn poll_readable(&self, timeout: i32) -> i32 {
        self.timeout.set(timeout);
        self.poll_result
    }
    fn recv_packet(&self, dst: &mut [u8]) -> Result<usize, String> {
        if self.bytes.len() <= dst.len() {
            dst[..self.bytes.len()].copy_from_slice(self.bytes);
        }
        Ok(self.bytes.len())
    }
}
fn run(args: &[&str], peer: &Peer) -> Result<Reply, CliError> {
    with_peer(
        &Options::parse_for(
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            false,
        )
        .expect("test inputs parse"),
        peer,
        |p| Ok(format!("/tmp/original/{p}")),
    )
}
fn ready(bytes: &[u8]) -> Peer<'_> {
    Peer {
        bytes,
        poll_result: 1,
        ..Peer::default()
    }
}
#[test]
fn command_request_uses_real_parser_and_wire_sort_order() {
    let p = ready(br#"{"ok":true}"#);
    assert_eq!(
        run(
            &[
                "set",
                "a video.mp4",
                "--seed",
                "33",
                "--cols",
                "200",
                "--mono",
                "--replay"
            ],
            &p
        ),
        Ok(Reply::Quiet)
    );
    assert_eq!(p.sent.borrow().as_slice(),
        br#"{"args":["set","--cols","200","--mono","--replay","--seed","33","/tmp/original/a video.mp4"],"version":1}"#);
    assert_eq!(p.timeout.get(), 30000);
}
#[test]
fn success_payload_is_only_exposed_for_status() {
    let p = ready(br#"{"current":"a video.mp4","running":true}"#);
    let data = json!({"current":"a video.mp4","running":true});
    assert_eq!(
        run(&["status"], &p),
        Ok(Reply::Status {
            data: data.clone(),
            compact: false
        })
    );
    assert_eq!(
        run(&["status", "--json"], &p),
        Ok(Reply::Status {
            data,
            compact: true
        })
    );
    assert_eq!(run(&["next"], &p), Ok(Reply::Quiet));
    assert_eq!(
        p.sent.borrow().as_slice(),
        br#"{"args":["next"],"version":1}"#
    );
}
#[test]
fn reply_errors_replace_normal_output() {
    assert_eq!(
        run(&["stop"], &ready(br#"{"error":"operation failed"}"#)),
        Err(CliError::Runtime("operation failed".into()))
    );
    assert_eq!(
        run(&["status"], &ready(br#"{"error":null}"#)),
        Err(CliError::Runtime(
            "[json.exception.type_error.302] type must be string, but is null".into()
        ))
    );
    assert_eq!(
        run(&["pause"], &Peer::default()),
        Err(CliError::Runtime(
            "No response in 30 s. Check glyphfall status".into()
        ))
    );
    assert_eq!(
        run(&["status"], &ready(b"")),
        Err(CliError::Runtime(
            "Empty or oversized control packet".into()
        ))
    );
}

#[test]
fn command_dispatch_consumes_the_real_client_packet() {
    use glyphfall_linux_client_bridge::dispatch_packet;
    use glyphfall_wire::Transport;
    let p = ready(br#"{"ok":true}"#);
    assert_eq!(
        run(&["set", "a video.mp4", "--seed", "33"], &p),
        Ok(Reply::Quiet)
    );
    let reply = dispatch_packet(Transport::LinuxSeqpacket, &p.sent.borrow(), |o| {
        assert_eq!(o.command, "set");
        assert_eq!(o.get("seed", ""), "33");
        assert_eq!(o.paths, ["/tmp/original/a video.mp4"]);
        Ok(br#"{"applied":true}"#.to_vec())
    });
    assert_eq!(reply, br#"{"applied":true}"#);
}

#[test]
fn invalid_and_oversized_server_requests_never_enter_the_daemon() {
    use glyphfall_linux_client_bridge::dispatch_packet;
    use glyphfall_wire::Transport::LinuxSeqpacket;
    for (packet, expected) in [
        (
            br#"{"args":["status"],"version":2}"#.as_slice(),
            "Unsupported protocol",
        ),
        (
            br#"{"args":["daemon"],"version":1}"#.as_slice(),
            "Not a client command",
        ),
        (
            br#"{"args":["capture","--does-not-exist"],"version":1}"#.as_slice(),
            "Unknown or duplicate option --does-not-exist",
        ),
    ] {
        let reply = dispatch_packet(LinuxSeqpacket, packet, |_| panic!("not valid"));
        assert!(
            serde_json::from_slice::<serde_json::Value>(&reply).unwrap()["error"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{reply:?}"
        );
    }
    let reply = dispatch_packet(LinuxSeqpacket, &vec![1; 65537], |_| panic!("oversized"));
    assert_eq!(reply, br#"{"error":"Empty or oversized control packet"}"#);
}
