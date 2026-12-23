// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows message-pipe connection and I/O state machines, independent of the ABI.
use std::fmt;

pub const ERROR_PIPE_BUSY: u32 = 231;
pub const ERROR_MORE_DATA: u32 = 234;
pub const ERROR_IO_PENDING: u32 = 997;
pub const ERROR_TIMEOUT: u32 = 1460;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub action: &'static str,
    pub code: Option<u32>,
}

impl Error {
    pub const fn system(action: &'static str, code: u32) -> Self {
        Self {
            action,
            code: Some(code),
        }
    }
    pub const fn protocol(action: &'static str) -> Self {
        Self { action, code: None }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(fmt, "{}", self.action)?;
        if let Some(code) = self.code {
            write!(fmt, ": {}", std::io::Error::from_raw_os_error(code as i32))?;
        }
        Ok(())
    }
}
impl std::error::Error for Error {}

const TIMEOUT: Error = Error::system("Daemon timed out", ERROR_TIMEOUT);
const BAD_ENDPOINT: Error = Error::protocol("Invalid Glyphfall control endpoint");
const OTHER_LOGON: Error = Error::protocol("Control endpoint belongs to a different logon");

pub trait Connect {
    type Pipe;
    fn create_file(&mut self) -> Result<Self::Pipe, u32>;
    fn remaining_ms(&mut self) -> u32;
    fn wait_named_pipe(&mut self, ms: u32) -> bool;
    fn server_session(&mut self, pipe: &Self::Pipe) -> Option<u32>;
    fn client_session(&mut self) -> Result<u32, Error>;
    fn server_pid(&mut self, pipe: &Self::Pipe) -> Option<u32>;
    fn set_message_mode(&mut self, pipe: &Self::Pipe) -> bool;
    fn same_logon(&mut self, pid: u32) -> Result<bool, Error>;
}

/// Never return a pipe until all endpoint and logon checks pass.
pub fn open_pipe<T: Connect>(api: &mut T) -> Result<(T::Pipe, u32), Error> {
    let connection = loop {
        match api.create_file() {
            Ok(pipe) => break pipe,
            Err(ERROR_PIPE_BUSY) => {
                let wait = api.remaining_ms();
                if wait == 0 || !api.wait_named_pipe(wait) {
                    return Err(TIMEOUT);
                }
            }
            Err(code) => return Err(Error::system("Connect to Glyphfall daemon", code)),
        }
    };
    let session = api.server_session(&connection).ok_or(BAD_ENDPOINT)?;
    if session != api.client_session()? {
        return Err(BAD_ENDPOINT);
    }
    let pid = api.server_pid(&connection).ok_or(BAD_ENDPOINT)?;
    if !api.set_message_mode(&connection) {
        return Err(BAD_ENDPOINT);
    }
    if !api.same_logon(pid)? {
        return Err(OTHER_LOGON);
    }
    Ok((connection, pid))
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Direction {
    Read,
    Write,
}

pub trait Transfer {
    fn begin(&mut self) -> Result<u32, u32>;
    fn wait(&mut self) -> bool;
    fn cancel(&mut self);
    fn complete(&mut self, blocking: bool) -> Result<u32, u32>;
}

/// Completes one operation, including waiting for cancelled I/O to settle.
/// A failed wait must not let the buffer or OVERLAPPED state leave scope.
pub fn transfer(api: &mut impl Transfer, direction: Direction, len: u32) -> Result<u32, Error> {
    let done = match api.begin() {
        Err(ERROR_IO_PENDING) => {
            if !api.wait() {
                api.cancel();
                let _ = api.complete(true);
                return Err(TIMEOUT);
            }
            api.complete(false)
        }
        immediate => immediate,
    };
    let bad = Error::protocol("Empty, incomplete or oversized control packet");
    match done {
        Err(ERROR_MORE_DATA) => Err(bad),
        Err(code) => Err(Error::system(
            match direction {
                Direction::Read => "Read control packet",
                Direction::Write => "Write control packet",
            },
            code,
        )),
        Ok(0) => Err(bad),
        // An over-report is impossible on the real ABI, but keeps safe callers bounded.
        Ok(n) if n > len || (direction == Direction::Write && n != len) => Err(bad),
        Ok(n) => Ok(n),
    }
}
