//! The private, half-duplex conversation with the app that started this run.
use formola_core::State;
use formola_sync::{Error, RecoveryKit, Result, accounts::Grant};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    io::{Read, Write},
    os::unix::net::UnixStream,
    thread::sleep,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

// Version 1 frames carry one workspace's anchor and version 3 frames the
// installation's account, each answered by a protected store. Version 2 asks
// a question. The app answers every frame before this side sends another.
const TALK: u8 = 2;
const ACCOUNT: u8 = 3;
const PENDING: u8 = 4;
const REQUEST: u8 = 0;
const RESPONSE: u8 = 1;
const SAVE: u8 = 2;
const CONFIRM: u8 = 3;
const KIT: u8 = 4;
const TICKET: u8 = 5;
const STEP: u8 = 6;
const NAMED: u8 = 7;
const CHOOSE: u8 = 8;
const LIMIT: usize = 8192;
const YES: [u8; 1] = [1];
/// Enough to find a file, read a server's terminal or reach another device.
const PERSON: Duration = Duration::from_secs(20 * 60);
const APP: Duration = Duration::from_secs(10);
const BEAT: Duration = Duration::from_millis(900);

fn encode(value: &Value) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| Error::Invalid)
}

pub struct Host {
    socket: UnixStream,
    beat: Cell<Instant>,
    stopped: Cell<bool>,
    /// The last thing it said about itself.
    now: RefCell<Value>,
}
impl Host {
    pub fn new(socket: UnixStream) -> Self {
        Self {
            socket,
            beat: Cell::new(Instant::now()),
            stopped: Cell::new(false),
            now: RefCell::new(json!({"step":"working"})),
        }
    }
    fn write(&self, version: u8, kind: u8, bytes: &[u8]) -> Result<()> {
        let [hi, lo] = u16::try_from(bytes.len())
            .map_err(|_| Error::Limit)?
            .to_be_bytes();
        self.socket
            .set_write_timeout(Some(APP))
            .and_then(|()| (&self.socket).write_all(&[version, kind, hi, lo]))
            .and_then(|()| (&self.socket).write_all(bytes))
            .map_err(|_| Error::Unknown)
    }
    fn read(&self, wait: Duration) -> Result<([u8; 2], Zeroizing<Vec<u8>>)> {
        let mut header = [0; 4];
        self.socket
            .set_read_timeout(Some(wait.max(APP)))
            .and_then(|()| (&self.socket).read_exact(&mut header))
            .map_err(|_| Error::Unknown)?;
        let [version, kind, hi, lo] = header;
        let size = usize::from(u16::from_be_bytes([hi, lo]));
        if size > LIMIT {
            return Err(Error::Invalid);
        }
        let mut bytes = Zeroizing::new(vec![0; size]);
        self.socket
            .set_read_timeout(Some(APP))
            .and_then(|()| (&self.socket).read_exact(&mut bytes))
            .map_err(|_| Error::Unknown)?;
        Ok(([version, kind], bytes))
    }
    fn exchange(&self, kind: u8, bytes: &[u8], wait: Duration) -> Result<Zeroizing<Vec<u8>>> {
        if bytes.len() > LIMIT {
            return Err(Error::Limit);
        }
        self.write(TALK, kind, bytes)?;
        let (header, answer) = self.read(wait)?;
        self.beat.set(Instant::now());
        if header != [TALK, kind] {
            return Err(Error::Invalid);
        }
        if answer.is_empty() {
            self.stopped.set(true);
            return Err(Error::Cancelled);
        }
        Ok(answer)
    }
    fn agree(&self, kind: u8, view: &Value, wait: Duration) -> Result<()> {
        if self.exchange(kind, &encode(view)?, wait)?.as_slice() == YES {
            Ok(())
        } else {
            Err(Error::Review)
        }
    }

    pub fn request(&self) -> Result<Zeroizing<Vec<u8>>> {
        match self.read(APP)? {
            ([TALK, REQUEST], bytes) => Ok(bytes),
            _ => Err(Error::Invalid),
        }
    }
    pub fn respond(&self, value: &Value) -> Result<()> {
        self.write(TALK, RESPONSE, &encode(value)?)
    }

    /// Hand over a new kit. The app reads its own saved file back.
    pub fn save(&self, kit: &RecoveryKit) -> Result<Zeroizing<Vec<u8>>> {
        let bytes = kit.export()?;
        let saved = self.exchange(SAVE, &bytes, PERSON)?;
        if saved != bytes {
            return Err(Error::Review);
        }
        Ok(saved)
    }
    /// The file a person kept a key in. `again` says that the last one they
    /// chose holds another key.
    pub fn kit(&self, again: bool) -> Result<Zeroizing<Vec<u8>>> {
        self.exchange(KIT, if again { &YES } else { &[] }, PERSON)
    }
    pub fn ticket(&self) -> Result<Zeroizing<String>> {
        let bytes = self.exchange(TICKET, &[], PERSON)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| Error::Invalid)?;
        Ok(Zeroizing::new(text.trim().to_owned()))
    }
    /// One question for a person, answered while `wait` lasts.
    pub fn confirm(&self, view: &Value, wait: Option<Duration>) -> Result<()> {
        self.agree(CONFIRM, view, wait.unwrap_or(PERSON))
    }
    pub fn choose(&self, view: &Value) -> Result<String> {
        let bytes = self.exchange(CHOOSE, &encode(view)?, PERSON)?;
        Ok(std::str::from_utf8(&bytes)
            .map_err(|_| Error::Invalid)?
            .to_owned())
    }
    /// Which workspace is about to fill the vacant slot. The app notes it, so an
    /// interrupted arrival can be finished, and a joined one gets its own
    /// protected slot for exactly this identity.
    pub fn named(&self, state: &State) -> Result<Value> {
        let identity = json!({"workspace":state.workspace(),"incarnation":state.incarnation(),
            "person":state.person(),"device":state.device(),
            "name":state.name(),"prefix":state.prefix()});
        self.agree(NAMED, &identity, APP)?;
        Ok(identity)
    }

    /// Say what is happening. The answer is whether to go on.
    pub fn step(&self, view: &Value) -> Result<()> {
        if self.stopped.get() {
            return Err(Error::Cancelled);
        }
        self.now.replace(view.clone());
        self.agree(STEP, view, APP)
    }
    /// Whether the person stopped this run. The library asks between requests,
    /// and the app hears the same step again, since that is still going on.
    /// An app that went away also stops it, at the next safe point.
    pub fn stopped(&self) -> bool {
        if !self.stopped.get() && self.beat.get().elapsed() >= BEAT {
            let now = self.now.borrow().clone();
            if self.step(&now).is_err() {
                self.stopped.set(true);
            }
        }
        self.stopped.get()
    }
    /// Wait for another device or a person elsewhere, and keep listening here.
    pub fn wait(&self, time: Duration, view: &Value) -> Result<()> {
        let end = Instant::now() + time;
        loop {
            self.step(view)?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            sleep(left.min(BEAT));
        }
    }

    /// Wait while whatever was said last goes on.
    pub fn rest(&self, time: Duration) -> Result<()> {
        let now = self.now.borrow().clone();
        self.wait(time, &now)
    }

    /// Everything this installation knows about being signed in.
    pub fn account(&self) -> Result<Option<Grant>> {
        self.write(ACCOUNT, 1, &[])?;
        match self.read(APP)? {
            ([ACCOUNT, 0], bytes) => Grant::open(&bytes).map(Some),
            ([ACCOUNT, 1], bytes) if bytes.is_empty() => Ok(None),
            ([ACCOUNT, 2], _) => Err(Error::Paused),
            _ => Err(Error::Storage),
        }
    }
    pub fn pending(&self) -> Result<Option<formola_sync::PendingRequest>> {
        self.write(PENDING, 1, &[])?;
        match self.read(APP)? {
            ([PENDING, 0], bytes) => formola_sync::PendingRequest::restore(&bytes).map(Some),
            ([PENDING, 1], bytes) if bytes.is_empty() => Ok(None),
            ([PENDING, 2], _) => Err(Error::Paused),
            _ => Err(Error::Storage),
        }
    }
    pub fn claim(&self, bytes: &[u8]) -> Result<()> {
        self.store(PENDING, 2, bytes)
    }
    pub fn save_pending(&self, request: Option<&formola_sync::PendingRequest>) -> Result<()> {
        match request {
            Some(request) => self.store(PENDING, 2, &request.save()?),
            None => self.store(PENDING, 3, &[]),
        }
    }
    pub fn keep_account(&self, grant: &Grant) -> Result<()> {
        self.store(ACCOUNT, 2, &grant.seal()?)
    }
    pub fn forget_account(&self) -> Result<()> {
        self.store(ACCOUNT, 3, &[])
    }
    fn store(&self, version: u8, kind: u8, bytes: &[u8]) -> Result<()> {
        self.write(version, kind, bytes)?;
        match self.read(APP)? {
            ([v, 0], bytes) if v == version && bytes.is_empty() => Ok(()),
            ([ACCOUNT, 2], _) => Err(Error::Paused),
            _ => Err(Error::Storage),
        }
    }
}
