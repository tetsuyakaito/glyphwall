// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux x86-64 SOCK_SEQPACKET transport; JSON is handled by the wire crate.
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
mod native;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
pub use native::*;
const LIMIT: usize = 65536;
pub trait PacketIo {
    fn send_packet(&self, bytes: &[u8]) -> Result<usize, String>;
    fn poll_readable(&self, timeout_ms: i32) -> i32;
    fn recv_packet(&self, dst: &mut [u8]) -> Result<usize, String>;
}
/// Already serialized envelope; preserves original reply-size replacement and read timeout.
pub fn request_via(io: &impl PacketIo, body: &[u8]) -> Result<Vec<u8>, String> {
    send_bounded(io, body)?;
    if io.poll_readable(30000) <= 0 {
        return Err("No response in 30 s. Check glyphfall status".into());
    }
    receive(io)
}
fn send_bounded(io: &impl PacketIo, body: &[u8]) -> Result<(), String> {
    let packet: &[u8] = if body.len() > LIMIT {
        br#"{"error":"Reply exceeds 64 KiB"}"#
    } else {
        body
    };
    // SOCK_SEQPACKET preserves message boundaries. Never send a remainder
    // as a second command or wait for a reply to a failed write.
    if io.send_packet(packet)? != packet.len() {
        return Err("Incomplete control packet write".into());
    }
    Ok(())
}
fn receive(io: &impl PacketIo) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; LIMIT];
    let len = io.recv_packet(&mut buf)?;
    match len {
        1..=LIMIT => {}
        _ => return Err("Empty or oversized control packet".into()),
    };
    buf.truncate(len);
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailedWrite(Result<usize, String>);
    impl PacketIo for FailedWrite {
        fn send_packet(&self, _: &[u8]) -> Result<usize, String> {
            self.0.clone()
        }
        fn poll_readable(&self, _: i32) -> i32 {
            panic!("must not wait for a response after a failed write")
        }
        fn recv_packet(&self, _: &mut [u8]) -> Result<usize, String> {
            panic!("must not read after a failed write")
        }
    }

    #[test]
    fn failed_send_returns_the_original_error_immediately() {
        let result = request_via(&FailedWrite(Err("broken pipe".into())), b"{}");
        assert_eq!(result.unwrap_err(), "broken pipe");
    }

    #[test]
    fn partial_or_zero_send_does_not_poll_or_split_the_request() {
        for n in [0, 1] {
            let result = request_via(&FailedWrite(Ok(n)), b"{}");
            assert_eq!(result.unwrap_err(), "Incomplete control packet write");
        }
    }
}
