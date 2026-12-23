// SPDX-License-Identifier: GPL-3.0-or-later
//! Listener-side contract independent of the Win32 ABI.
use crate::{decode_packet, request_arguments, require_client_command, Transport};
#[cfg(any(windows, test))]
use std::collections::VecDeque;

pub const ERROR_PIPE_CONNECTED: u32 = 535;
pub const MAX_PENDING: usize = 64;
pub const READ_TIMEOUT_MS: u64 = 500;
pub const REPLY_TIMEOUT_MS: u64 = 100;

pub trait Incoming {
    fn start(&mut self) -> Result<(), u32>;
    fn wait_for_connect(&mut self) -> bool;
    fn cancel(&mut self);
    fn finish(&mut self, blocking: bool) -> bool;
}

pub fn connect(incoming: &mut impl Incoming) -> bool {
    match incoming.start() {
        Ok(()) | Err(ERROR_PIPE_CONNECTED) => true,
        Err(crate::win_policy::ERROR_IO_PENDING) => {
            if incoming.wait_for_connect() {
                incoming.finish(false)
            } else {
                incoming.cancel();
                incoming.finish(true);
                false
            }
        }
        Err(_) => false,
    }
}

pub fn check_session(sender: Option<u32>, current: u32) -> Result<(), &'static str> {
    if sender == Some(current) {
        Ok(())
    } else {
        Err("Wrong interactive session")
    }
}

pub fn validate<T>(
    message: &[u8],
    parse_cli: impl FnOnce(Vec<String>) -> Result<(String, T), String>,
) -> Result<T, String> {
    let packet = decode_packet(Transport::WindowsMessagePipe, message)?;
    let args = request_arguments(&packet)?;
    let (command, options) = parse_cli(args)?;
    require_client_command(&command)?;
    Ok(options)
}

#[cfg(any(windows, test))]
#[derive(Debug)]
pub(crate) struct Queue<T>(VecDeque<T>);
#[cfg(any(windows, test))]
impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self(VecDeque::new())
    }
}
#[cfg(any(windows, test))]
impl<T> Queue<T> {
    pub(crate) fn push(&mut self, item: T) -> Result<(), T> {
        if self.0.len() == MAX_PENDING {
            Err(item)
        } else {
            self.0.push_back(item);
            Ok(())
        }
    }
    pub(crate) fn pop(&mut self) -> Option<T> {
        self.0.pop_front()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode_request;

    #[test]
    fn queue_limit_fifo_and_resume() {
        let mut queue = Queue::default();
        assert!(queue.is_empty());
        for i in 0..MAX_PENDING {
            assert_eq!(queue.push(i), Ok(()));
        }
        assert_eq!(queue.push(MAX_PENDING), Err(MAX_PENDING));
        assert_eq!(queue.pop(), Some(0));
        assert_eq!(queue.push(MAX_PENDING), Ok(()));
        for i in 1..=MAX_PENDING {
            assert_eq!(queue.pop(), Some(i));
        }
        assert!(queue.is_empty());
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn only_same_session() {
        assert_eq!(check_session(None, 7), Err("Wrong interactive session"));
        assert_eq!(check_session(Some(6), 7), Err("Wrong interactive session"));
        assert_eq!(check_session(Some(7), 7), Ok(()));
    }

    #[test]
    fn one_message_boundary_before_cli() {
        for frame in [
            b"{}".as_slice(),
            br#"{"args":["status"],"version":2}"#,
            br#"{"args":["status"],"version":1}{"args":["stop"],"version":1}"#,
        ] {
            assert!(validate::<()>(frame, |_unused| panic!(
                "invalid packet reached options parser"
            ))
            .is_err());
        }
    }

    #[test]
    fn valid_unicode_roundtrip_and_command_gate_after_parser() {
        let frame = |args: &[&str]| {
            encode_request(
                Transport::WindowsMessagePipe,
                &args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>(),
            )
            .unwrap()
        };
        let f = frame(&["set", "C:/壁紙/photo one.png"]);
        assert_eq!(
            validate(&f, |a| Ok((a[0].clone(), a))).unwrap(),
            ["set", "C:/壁紙/photo one.png"]
        );
        let f = frame(&["daemon", "--not-valid"]);
        assert_eq!(
            validate::<()>(&f, |_| Err("unknown flag".into())).unwrap_err(),
            "unknown flag"
        );
        assert_eq!(
            validate(&f, |a| Ok((a[0].clone(), ()))).unwrap_err(),
            "Not a client command"
        );
        let f = frame(&["capture"]);
        assert_eq!(
            validate(&f, |a| Ok((a[0].clone(), ()))).unwrap_err(),
            "Not a client command"
        );
    }
}
