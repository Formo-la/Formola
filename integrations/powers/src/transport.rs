//! Transport limits are separate from effect limits in the writer.
use crate::{
    Error, Profile, Result,
    broker::{PER_MINUTE, REQUESTS, now},
    mcp::Mcp,
};
use serde_json::Value;
use std::{
    collections::VecDeque,
    io::{BufRead, Read, Write},
    time::Duration,
};

pub(crate) struct Budget {
    calls: usize,
    bytes: usize,
    history: VecDeque<Duration>,
    profile: Profile,
}
impl Budget {
    pub(crate) fn new(profile: Profile) -> Self {
        Self {
            calls: 0,
            bytes: 0,
            history: VecDeque::new(),
            profile,
        }
    }
    #[cfg(unix)]
    pub(crate) fn receive(&mut self, input: &mut impl BufRead) -> Result<Option<Value>> {
        let Some((v, n)) = frame(input, self.profile.frame_limit())? else {
            return Ok(None);
        };
        self.debit(n, true)?;
        Ok(Some(v))
    }
    fn debit(&mut self, n: usize, incoming: bool) -> Result<()> {
        if n > self.profile.frame_limit()
            || self.bytes.saturating_add(n) > self.profile.total_limit()
        {
            return Err(Error::Limit);
        }
        self.bytes += n;
        if incoming {
            let t = now();
            self.history
                .retain(|a| t.saturating_sub(*a) < Duration::from_secs(60));
            if self.calls >= REQUESTS || self.history.len() >= PER_MINUTE {
                return Err(Error::Limit);
            }
            self.history.push_back(t);
            self.calls += 1;
        }
        Ok(())
    }
}

fn frame(input: &mut impl BufRead, max: usize) -> Result<Option<(Value, usize)>> {
    let mut bytes = vec![];
    let n = input.take(max as u64).read_until(b'\n', &mut bytes)?;
    if n == 0 {
        return Ok(None);
    }
    if !bytes.ends_with(b"\n") {
        return Err(Error::Invalid);
    }
    let value = formola_protocol::decode(&bytes).map_err(|_| Error::Invalid)?;
    Ok(Some((value, n)))
}

pub(crate) fn send(output: &mut impl Write, v: &Value, budget: &mut Budget) -> Result<()> {
    let mut data = serde_json::to_vec(v).map_err(|_| Error::Invalid)?;
    data.push(b'\n');
    budget.debit(data.len(), false)?;
    output.write_all(&data)?;
    output.flush()?;
    Ok(())
}

#[cfg(unix)]
pub(crate) fn discovery(input: &mut impl BufRead, output: &mut impl Write) -> Result<()> {
    let mut mcp = Mcp::default();
    let mut budget = Budget::new(crate::Profile::Assistant);
    while let Some(v) = budget.receive(input)? {
        if let Some(r) = mcp.dispatch(&v, |_, _| Err(Error::Denied))? {
            send(output, &r, &mut budget)?;
        }
    }
    Ok(())
}

use crate::Broker;
/// A trusted controller separate from the requesting pipe. It must never block
/// past cancellation. Call the Stop handle directly on controller loss.
pub trait Channel {
    fn launched(&mut self) {}
    fn confirm_read(&mut self, disclosure: &Value, cancel: &dyn Fn() -> bool) -> bool;
    /// Called on the control thread with redacted effects and any pending
    /// suggestion. Return an ID only on explicit review of that proposal.
    fn inspect(&mut self, broker: &Broker) -> Option<String>;
    /// Accept only the preapproved local GitHub intent for this grant,
    /// issue, expected revision, session branch and base commit. Persist
    /// the grant and op with the intent before any dispatch. Return Ok
    /// only after readback, Error::Uncertain on unverified outcomes.
    fn draft_pr(&mut self, _granted: &Value, _cancel: &dyn Fn() -> bool) -> Result<()> {
        Err(Error::Denied)
    }
    fn decision(&mut self, op: &str, result: Result<Value>);
}

#[cfg(unix)]
mod stream {
    use super::*;
    use crate::{
        Stop,
        broker::{TIMEOUT, dispatch},
        wire,
    };
    use formola_store::Workspace;
    use std::{
        io::BufReader,
        os::unix::net::UnixStream,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
            mpsc::{RecvTimeoutError, SyncSender, sync_channel},
        },
        thread,
    };

    struct Request {
        packet: Value,
        since: Duration,
        cancelled: Arc<AtomicBool>,
    }

    type Inflight = Mutex<Option<(Value, Arc<AtomicBool>)>>;

    fn cancellation(v: &Value, profile: Profile) -> Result<Option<&Value>> {
        if profile == Profile::Assistant && v["method"] == "notifications/cancelled" {
            if v["jsonrpc"] != "2.0"
                || !wire::fields(v, &["jsonrpc", "method", "params"], &[])
                || !wire::fields(&v["params"], &["requestId"], &["reason"])
                || v["params"]
                    .get("reason")
                    .is_some_and(|r| r.as_str().is_none_or(|s| s.len() > 512))
                || !crate::mcp::valid_id(&v["params"]["requestId"])
            {
                return Err(Error::Invalid);
            }
            return Ok(Some(&v["params"]["requestId"]));
        }
        if profile != Profile::Assistant
            && matches!(
                v["method"].as_str(),
                Some("session.cancel" | "access.cancel")
            )
        {
            wire::request(v, profile == Profile::Command)?;
            return Ok(Some(&v["params"]["requestId"]));
        }
        Ok(None)
    }

    // A quiet pipe can wait for the next request. Once any bytes arrive
    // its remaining chunks share one deadline with validation and dispatch.
    struct Input {
        stream: UnixStream,
        since: Option<Duration>,
    }
    impl Read for Input {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            let remaining = self
                .since
                .map(|start| TIMEOUT.saturating_sub(now().saturating_sub(start)));
            if remaining == Some(Duration::ZERO) {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(remaining)?;
            self.stream.read(bytes)
        }
    }

    // One absolute deadline from the first byte through the final response.
    // A slow reader must not receive another full timeout on each short write.
    struct Output<'a> {
        stream: &'a mut UnixStream,
        deadline: Duration,
        active: &'a dyn Fn() -> bool,
    }
    impl Write for Output<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let remaining = self.deadline.saturating_sub(now());
            if remaining.is_zero() || !(self.active)() {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            self.stream.set_write_timeout(Some(remaining))?;
            self.stream.write(bytes)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.stream.flush()
        }
    }

    #[test]
    fn no_response_bytes_after_expiration_or_revocation() {
        let (mut stream, mut peer) = UnixStream::pair().unwrap();
        for (deadline, enabled) in [(now(), true), (now() + TIMEOUT, false)] {
            let mut response = Output {
                stream: &mut stream,
                deadline,
                active: &|| enabled,
            };
            assert_eq!(
                response.write_all(b"discard").unwrap_err().kind(),
                std::io::ErrorKind::TimedOut
            );
        }
        drop(stream);
        assert_eq!(peer.read(&mut [0; 8]).unwrap(), 0);
    }

    #[test]
    fn partial_frame_has_one_clock_and_cancel_has_closed_fields() {
        let (stream, mut peer) = UnixStream::pair().unwrap();
        let mut reader = Input {
            stream,
            since: Some(now().saturating_sub(TIMEOUT)),
        };
        peer.write_all(b"{}\n").unwrap();
        assert_eq!(
            reader.read(&mut [0u8; 3]).unwrap_err().kind(),
            std::io::ErrorKind::TimedOut
        );
        // A quiet grant can still start a new frame.
        reader.since = None;
        assert_eq!(reader.read(&mut [0u8; 3]).unwrap(), 3);
        let mut packet = serde_json::json!({"jsonrpc":"2.0","method":"notifications/cancelled",
            "params":{"requestId":1,"reason":"stop"}});
        assert_eq!(
            cancellation(&packet, Profile::Assistant).unwrap(),
            packet["params"].get("requestId")
        );
        for bad in [
            serde_json::json!({"secret":1}),
            serde_json::json!("x".repeat(513)),
        ] {
            packet["params"]["reason"] = bad;
            assert_eq!(
                cancellation(&packet, Profile::Assistant),
                Err(Error::Invalid)
            );
        }
    }

    fn receive(
        stream: UnixStream,
        tx: SyncSender<Request>,
        active: &Inflight,
        profile: Profile,
        stop: &Stop,
        budget: &Mutex<Budget>,
    ) -> Result<()> {
        let mut reader = BufReader::new(Input {
            stream,
            since: None,
        });
        let cap = profile.frame_limit();
        let mut ids = std::collections::BTreeSet::new();
        loop {
            reader.get_mut().since = None;
            if reader.fill_buf()?.is_empty() || stop.stopped() {
                break;
            }
            let since = now();
            reader.get_mut().since = Some(since);
            let (v, n) = frame(&mut reader, cap)?.ok_or(Error::Invalid)?;
            budget.lock().map_err(|_| Error::Denied)?.debit(n, true)?;
            if profile != Profile::Assistant && !ids.insert(wire::id(&v["id"])?.to_owned()) {
                return Err(Error::Invalid);
            }
            if let Some(id) = cancellation(&v, profile)? {
                if let Some((current, flag)) = &*active.lock().map_err(|_| Error::Denied)?
                    && current == id
                {
                    flag.store(true, Ordering::Release);
                }
                continue;
            }
            let cancelled = Arc::new(AtomicBool::new(false));
            if let Some(id) = v.get("id") {
                let mut slot = active.lock().map_err(|_| Error::Denied)?;
                if slot.is_some() {
                    return Err(Error::Limit);
                }
                *slot = Some((id.clone(), cancelled.clone()));
            }
            tx.try_send(Request {
                packet: v,
                since,
                cancelled,
            })
            .map_err(|_| Error::Limit)?;
        }
        Ok(())
    }

    /// Own this single-use pipe until Stop, end of input, failure or expiry. A
    /// failed transport can leave a committed write. Reconcile at the controller.
    pub fn serve(
        w: &mut Workspace,
        mut broker: Broker,
        mut stream: UnixStream,
        controller: &mut impl Channel,
    ) -> Result<()> {
        broker.check(w)?;
        let reader = stream.try_clone()?;
        let profile = broker.profile();
        if profile == Profile::Plugin {
            return Err(Error::Denied);
        }
        let budget = Mutex::new(Budget::new(profile));
        let mut mcp = Mcp::default();
        let stop = broker.stop_handle();
        let active = Inflight::new(None);
        let (tx, rx) = sync_channel(2);
        struct Guard(Stop);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.revoke();
            }
        }
        stop.attach(&stream)?;
        let guard = Guard(stop.clone());
        thread::scope(|scope| {
            let guard = guard;
            let input = scope.spawn(|| {
                let result = receive(reader, tx, &active, profile, &stop, &budget);
                stop.revoke();
                result
            });
            let outcome = (|| {
                while broker.active() {
                    if let Some(id) = controller.inspect(&broker) {
                        let answer = broker.approve_proposal(w, &id);
                        controller.decision(&id, answer);
                    }
                    let idle = if broker.proposal().is_some() {
                        Duration::from_millis(200)
                    } else {
                        Duration::from_secs(1)
                    };
                    let req =
                        match rx.recv_timeout(idle.min(broker.deadline().saturating_sub(now()))) {
                            Ok(req) => req,
                            Err(RecvTimeoutError::Timeout) => continue,
                            Err(RecvTimeoutError::Disconnected) => break,
                        };
                    let cancel = || {
                        stop.stopped()
                            || req.cancelled.load(Ordering::Acquire)
                            || now().saturating_sub(req.since) >= TIMEOUT
                    };
                    if !broker.active() {
                        break;
                    }
                    let reply = dispatch(
                        Some((&mut broker, w)),
                        &mut mcp,
                        &req.packet,
                        controller,
                        &cancel,
                    )?;
                    if let Some(mut value) = reply {
                        broker.check(w)?;
                        let mut slot = active.lock().map_err(|_| Error::Denied)?;
                        // Cancellation can win while checking the store after
                        // dispatch. Preserve a committed write's actual receipt.
                        if cancel() {
                            let method = req.packet["method"].as_str();
                            if profile == Profile::Assistant
                                && method == Some("tools/call")
                                && value["result"]["isError"] == false
                            {
                                if req.packet["params"]["name"] == "issue.propose" {
                                    broker.discard_proposal();
                                }
                                value = crate::mcp::cancelled(&req.packet["id"]);
                            } else if matches!(
                                method,
                                Some(
                                    "access.read"
                                        | "access.hello"
                                        | "session.read"
                                        | "session.propose"
                                )
                            ) && value.get("result").is_some()
                            {
                                if method == Some("session.propose") {
                                    broker.discard_proposal();
                                }
                                value = wire::response(&req.packet["id"], Err(Error::Cancelled));
                            }
                        }
                        if !broker.active() {
                            return Err(Error::Denied);
                        }
                        send(
                            &mut Output {
                                stream: &mut stream,
                                deadline: broker.deadline().min(req.since + TIMEOUT),
                                active: &|| broker.active(),
                            },
                            &value,
                            &mut *budget.lock().map_err(|_| Error::Denied)?,
                        )?;
                        *slot = None;
                    }
                }
                Ok(())
            })();
            drop(guard);
            let read_result = input.join().map_err(|_| Error::Unavailable)?;
            outcome.and(read_result)
        })
    }
}
#[cfg(unix)]
pub use stream::serve;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_and_total_limits_apply_across_both_directions() {
        use crate::Profile::*;
        for (profile, frame, total) in [
            (Machine, 32768, 524288),
            (Assistant, 32768, 524288),
            (Plugin, 262144, 524288),
            (Command, 262144, 2097152),
        ] {
            let mut budget = Budget::new(profile);
            assert_eq!(budget.debit(frame + 1, false), Err(Error::Limit));
            for i in 0..total / frame {
                budget.debit(frame, i % 2 == 0).unwrap();
            }
            assert_eq!(budget.debit(1, true), Err(Error::Limit));
        }
    }
    #[test]
    fn reject_noncanonical_input() {
        for text in [
            b"{}".as_slice(),
            b"{\"v\":1,\"v\":2}\n",
            b"{\"v\":1,\"\\u0076\":2}\n",
            b"[]\n",
            b"{}\r",
        ] {
            assert!(frame(&mut &text[..], 40).is_err());
        }
        assert!(frame(&mut &b"{}\n"[..], 2).is_err());
        assert!(frame(&mut &b"{}\n"[..], 3).unwrap().is_some());
        let mut quota = Budget::new(crate::Profile::Machine);
        for _ in 0..30 {
            quota.debit(12, true).unwrap()
        }
        assert_eq!(quota.debit(1, true), Err(Error::Limit));
        let mut quota = Budget::new(crate::Profile::Machine);
        for _ in 0..16 {
            quota.debit(32768, false).unwrap()
        }
        assert_eq!(quota.debit(1, false), Err(Error::Limit));
    }
}
