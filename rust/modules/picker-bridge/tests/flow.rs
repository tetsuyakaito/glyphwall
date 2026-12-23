// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_picker_bridge::*;
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Transcript {
    requests: Vec<Vec<u8>>,
    reads: usize,
    dropped: usize,
}
struct Mock {
    record: Rc<RefCell<Transcript>>,
    input: Vec<u8>,
    send_short: bool,
    raw_len: Option<usize>,
}
impl Drop for Mock {
    fn drop(&mut self) {
        self.record.borrow_mut().dropped += 1;
    }
}
impl Peer for Mock {
    fn fd(&self) -> Option<i32> {
        None
    }
    fn send(&mut self, b: &[u8]) -> Option<usize> {
        self.record.borrow_mut().requests.push(b.to_vec());
        Some(b.len() - usize::from(self.send_short))
    }
    fn receive(&mut self, b: &mut [u8]) -> Result<usize, String> {
        self.record.borrow_mut().reads += 1;
        b[..self.input.len()].copy_from_slice(&self.input);
        Ok(self.raw_len.unwrap_or(self.input.len()))
    }
}
fn run(
    args: &[String],
    body: &[u8],
    short: bool,
    len: Option<usize>,
) -> (Exchange, Rc<RefCell<Transcript>>) {
    let record = Rc::new(RefCell::new(Transcript::default()));
    let peer = Mock {
        record: record.clone(),
        input: body.into(),
        send_short: short,
        raw_len: len,
    };
    (Exchange::start(args, || Ok(Box::new(peer))), record)
}
#[test]
fn packets_preserve_utf8_and_boundary() {
    let empty = vec!["set".into(), "".into()];
    let overhead = request_packet(&empty).unwrap().len();
    let full = vec!["set".into(), "x".repeat(65_536 - overhead)];
    assert_eq!(request_packet(&full).unwrap().len(), 65_536);
    let (mut ex, record) = run(&full, b"{}", false, None);
    assert!(ex.waiting());
    assert!(ex.advance(Event::Readable).unwrap().error.is_empty());
    assert_eq!(record.borrow().requests[0].len(), 65_536);
    let extra = vec!["set".into(), "x".repeat(65_537 - overhead)];
    let (mut ex, record) = run(&extra, b"", false, None);
    assert!(!ex.waiting());
    assert!(record.borrow().requests.is_empty());
    assert_eq!(
        ex.advance(Event::Start).unwrap().error,
        "Cannot send Glyphfall control packet."
    );
    assert_eq!(
        request_packet(&["status".into(), "夜\0\n\"".into()]).unwrap(),
        "{\"args\":[\"status\",\"夜\\u0000\\n\\\"\"],\"version\":1}".as_bytes()
    );
}
#[test]
fn deadlines_finish_once_without_reading() {
    for (command, ms) in [("status", 1500), ("adjust", 8000), ("set", 8000)] {
        let (mut x, record) = run(&[command.into()], b"{\"ok\":true}", false, None);
        assert_eq!(x.timeout(), ms);
        assert_eq!(x.advance(Event::Start), None);
        assert!(x.advance(Event::Deadline).unwrap().timeout);
        assert!(x.advance(Event::Readable).is_none());
        assert_eq!(record.borrow().reads, 0);
        assert_eq!(record.borrow().dropped, 1);
    }
}
#[test]
fn malformed_packet_and_short_send_are_different() {
    for (body, len, message) in [
        (b"[1]".as_slice(), None, "Malformed daemon reply."),
        (
            b"{}".as_slice(),
            Some(65_537),
            "Empty or oversized control packet",
        ),
        (b"".as_slice(), None, "Empty or oversized control packet"),
        (
            b"{\"error\":12}".as_slice(),
            None,
            "[json.exception.type_error.302] type must be string, but is number",
        ),
    ] {
        let (mut ex, record) = run(&["adjust".into()], body, false, len);
        assert_eq!(ex.advance(Event::Readable).unwrap().error, message);
        assert_eq!(record.borrow().reads, 1);
        assert_eq!(ex.advance(Event::Deadline), None);
    }
    let (mut ex, record) = run(&["adjust".into()], b"{}", true, None);
    assert!(!ex.waiting());
    assert_eq!(
        ex.advance(Event::Start).unwrap().error,
        "Cannot send Glyphfall control packet."
    );
    assert_eq!(record.borrow().reads, 0);
}
#[test]
fn open_failure_wins_over_oversize_and_preserves_absent() {
    let mut ex = Exchange::start(&["set".into(), "x".repeat(65_537)], || {
        Err(OpenError {
            message: "no socket".into(),
            absent: true,
        })
    });
    assert_eq!(
        ex.advance(Event::Start),
        Some(Reply {
            error: "no socket".into(),
            absent: true,
            ..Reply::default()
        })
    );
}
