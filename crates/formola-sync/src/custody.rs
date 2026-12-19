//! Single-client transport to a trusted installation custodian. The host gives
//! its verified sync worker one socketpair endpoint, never a path to connect to.
use crate::{Error, Protector, Result};
use std::{
    cell::Cell,
    io::{Read, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const MAX: usize = 1024;
const READ: u8 = 1;
const REPLACE: u8 = 2;

#[derive(Clone, Copy)]
enum State {
    Fresh,
    Observed,
    Closed(Error),
}

/// A dedicated, blocking socketpair endpoint. The parent binds the other end
/// to one Keychain slot for its entire lifetime. Never expose this descriptor
/// to local/v2, user-selected executables, the relay, or a listener.
pub struct ChannelProtector {
    socket: UnixStream,
    state: Cell<State>,
}

impl ChannelProtector {
    pub fn new(socket: UnixStream) -> Result<Self> {
        if !socket.local_addr().is_ok_and(|a| a.is_unnamed())
            || !socket.peer_addr().is_ok_and(|a| a.is_unnamed())
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            socket,
            state: Cell::new(State::Fresh),
        })
    }

    fn exchange(&self, operation: u8, body: &[u8]) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match self.state.get() {
            State::Closed(error) => return Err(error),
            State::Fresh if operation == REPLACE => return Err(Error::Continuity),
            _ => {}
        }
        let result = self.transfer(operation, body);
        match &result {
            Ok(_) => self.state.set(State::Observed),
            Err(error) => {
                self.state.set(State::Closed(*error));
                let _ = self.socket.shutdown(Shutdown::Both);
            }
        }
        result
    }

    fn transfer(&self, operation: u8, body: &[u8]) -> Result<Option<Zeroizing<Vec<u8>>>> {
        // Losing a reply after a write can mean the new anchor is already
        // installed. A reconnect must check continuity before doing any work.
        let failure = if operation == READ {
            Error::Storage
        } else {
            Error::Unknown
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        let remaining = || {
            deadline
                .checked_duration_since(Instant::now())
                .ok_or(failure)
        };
        let mut socket = &self.socket;
        let [hi, lo] = (body.len() as u16).to_be_bytes();
        let request = [1, operation, hi, lo];
        for mut bytes in [request.as_slice(), body] {
            while !bytes.is_empty() {
                socket
                    .set_write_timeout(Some(remaining()?))
                    .map_err(|_| failure)?;
                let sent = socket.write(bytes).map_err(|_| failure)?;
                if sent == 0 {
                    return Err(failure);
                }
                bytes = &bytes[sent..];
            }
        }
        let mut receive = |mut bytes: &mut [u8]| -> Result<()> {
            while !bytes.is_empty() {
                socket
                    .set_read_timeout(Some(remaining()?))
                    .map_err(|_| failure)?;
                let n = socket.read(bytes).map_err(|_| failure)?;
                if n == 0 {
                    return Err(failure);
                }
                bytes = &mut bytes[n..];
            }
            Ok(())
        };
        let mut reply = [0; 4];
        receive(&mut reply)?;
        let [version, status, hi, lo] = reply;
        let size = usize::from(u16::from_be_bytes([hi, lo]));
        match (version, status, size) {
            (1, 0, 1..=MAX) if operation == READ => {
                let mut anchor = Zeroizing::new(vec![0; size]);
                receive(&mut anchor)?;
                Ok(Some(anchor))
            }
            (1, 0, 0) if operation == REPLACE => Ok(None),
            (1, 1, 0) if operation == READ => Ok(None),
            (1, 2, 0) => Err(Error::Paused),
            (1, 3, 0) => Err(Error::Revoked),
            (1, 4, 0) => Err(Error::Continuity),
            _ => Err(failure),
        }
    }
}

impl Protector for ChannelProtector {
    fn read(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        self.exchange(READ, &[])
    }

    fn replace(&mut self, secret: &[u8]) -> Result<()> {
        if secret.is_empty() || secret.len() > MAX {
            return Err(Error::Invalid);
        }
        self.exchange(REPLACE, secret).map(|_| ())
    }
}
