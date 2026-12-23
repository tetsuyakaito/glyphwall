// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_wire::win_policy::*;
use std::collections::VecDeque;

struct Mock {
    create: VecDeque<Result<u32, u32>>,
    remaining: u32,
    wait: bool,
    endpoint_session: Option<u32>,
    own_session: Result<u32, Error>,
    pid: Option<u32>,
    message_mode: bool,
    logon: Result<bool, Error>,
    trace: Vec<&'static str>,
}
impl Default for Mock {
    fn default() -> Self {
        Self {
            create: VecDeque::from([Ok(42)]),
            remaining: 30,
            wait: true,
            endpoint_session: Some(3),
            own_session: Ok(3),
            pid: Some(4),
            message_mode: true,
            logon: Ok(true),
            trace: vec![],
        }
    }
}
impl Connect for Mock {
    type Pipe = u32;
    fn create_file(&mut self) -> Result<u32, u32> {
        self.trace.push("open");
        self.create.pop_front().unwrap()
    }
    fn remaining_ms(&mut self) -> u32 {
        self.trace.push("remaining");
        self.remaining
    }
    fn wait_named_pipe(&mut self, ms: u32) -> bool {
        self.trace.push("wait");
        assert_eq!(ms, self.remaining);
        self.wait
    }
    fn server_session(&mut self, pipe: &u32) -> Option<u32> {
        self.trace.push("server session");
        assert_eq!(*pipe, 42);
        self.endpoint_session
    }
    fn client_session(&mut self) -> Result<u32, Error> {
        self.trace.push("client session");
        self.own_session.clone()
    }
    fn server_pid(&mut self, pipe: &u32) -> Option<u32> {
        self.trace.push("pid");
        assert_eq!(*pipe, 42);
        self.pid
    }
    fn set_message_mode(&mut self, pipe: &u32) -> bool {
        self.trace.push("message mode");
        assert_eq!(*pipe, 42);
        self.message_mode
    }
    fn same_logon(&mut self, pid: u32) -> Result<bool, Error> {
        self.trace.push("logon");
        assert_eq!(pid, 4);
        self.logon.clone()
    }
}
#[test]
fn busy_retry_then_all_endpoint_checks() {
    let mut a = Mock {
        create: VecDeque::from([Err(ERROR_PIPE_BUSY), Err(ERROR_PIPE_BUSY), Ok(42)]),
        ..Mock::default()
    };
    assert_eq!(open_pipe(&mut a), Ok((42, 4)));
    assert_eq!(
        a.trace,
        [
            "open",
            "remaining",
            "wait",
            "open",
            "remaining",
            "wait",
            "open",
            "server session",
            "client session",
            "pid",
            "message mode",
            "logon"
        ]
    );
}
#[test]
fn busy_timeout_skips_zero_wait() {
    let mut a = Mock {
        create: VecDeque::from([Err(ERROR_PIPE_BUSY)]),
        remaining: 0,
        ..Mock::default()
    };
    assert_eq!(
        open_pipe(&mut a),
        Err(Error::system("Daemon timed out", ERROR_TIMEOUT))
    );
    assert_eq!(a.trace, ["open", "remaining"]);
}
#[test]
fn failed_availability_wait_is_timeout() {
    let mut a = Mock {
        create: VecDeque::from([Err(ERROR_PIPE_BUSY)]),
        wait: false,
        ..Mock::default()
    };
    assert_eq!(
        open_pipe(&mut a),
        Err(Error::system("Daemon timed out", ERROR_TIMEOUT))
    );
    assert_eq!(a.trace, ["open", "remaining", "wait"]);
}
#[test]
fn does_not_retry_non_busy_error() {
    let mut a = Mock {
        create: VecDeque::from([Err(5)]),
        ..Mock::default()
    };
    assert_eq!(
        open_pipe(&mut a),
        Err(Error::system("Connect to Glyphfall daemon", 5))
    );
    assert_eq!(a.trace, ["open"]);
}
#[test]
fn invalid_session_pid_or_message_mode_fails_closed() {
    let default = Mock::default;
    let variants = [
        (
            Mock {
                endpoint_session: None,
                ..default()
            },
            vec!["open", "server session"],
        ),
        (
            Mock {
                endpoint_session: Some(0),
                ..default()
            },
            vec!["open", "server session", "client session"],
        ),
        (
            Mock {
                pid: None,
                ..default()
            },
            vec!["open", "server session", "client session", "pid"],
        ),
        (
            Mock {
                message_mode: false,
                ..default()
            },
            vec![
                "open",
                "server session",
                "client session",
                "pid",
                "message mode",
            ],
        ),
    ];
    for (mut a, trace) in variants {
        assert_eq!(
            open_pipe(&mut a),
            Err(Error::protocol("Invalid Glyphfall control endpoint"))
        );
        assert_eq!(a.trace, trace);
    }
}
#[test]
fn missing_matching_logon_is_not_a_connection() {
    let mut a = Mock {
        logon: Ok(false),
        ..Mock::default()
    };
    assert_eq!(
        open_pipe(&mut a),
        Err(Error::protocol(
            "Control endpoint belongs to a different logon"
        ))
    );
    assert_eq!(a.trace.last(), Some(&"logon"));
}
#[test]
fn token_lookup_error_is_not_a_connection() {
    let error = Error::system("Read logon SID", 5);
    let mut a = Mock {
        logon: Err(error.clone()),
        ..Mock::default()
    };
    assert_eq!(open_pipe(&mut a), Err(error));
}
