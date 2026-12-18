//! Transport limits are separate from effect limits in the writer.
use crate::{Error, Result, broker::Budget, mcp::Mcp};
use serde_json::Value;
use std::io::{BufRead, Read, Write};

pub(crate) fn frame(input: &mut impl BufRead, max: usize) -> Result<Option<(Value, usize)>> {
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
    while let Some((v, n)) = frame(input, 32768)? {
        budget.debit(n, true)?;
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
        Profile, Stop,
        broker::{dispatch, now},
        wire,
    };
    use formola_store::Workspace;
    use std::{
        io::BufReader,
        net::Shutdown,
        os::unix::net::UnixStream,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
            mpsc::{RecvTimeoutError, SyncSender, sync_channel},
        },
        thread,
        time::Duration,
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

    fn receive(
        stream: UnixStream,
        tx: SyncSender<Request>,
        active: &Inflight,
        profile: Profile,
        stop: &Stop,
        budget: &Mutex<Budget>,
    ) -> Result<()> {
        let mut reader = BufReader::new(stream);
        let cap = if profile == Profile::Command {
            262144
        } else {
            32768
        };
        let mut ids = std::collections::BTreeSet::new();
        while let Some((v, n)) = frame(&mut reader, cap)? {
            if stop.stopped() {
                break;
            }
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
                since: now(),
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
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        let profile = broker.profile();
        if profile == Profile::Plugin {
            return Err(Error::Denied);
        }
        let budget = Mutex::new(Budget::new(profile));
        let mut mcp = Mcp::default();
        let stop = broker.stop_handle();
        let active = Inflight::new(None);
        let (tx, rx) = sync_channel(2);
        struct Guard(UnixStream, Stop);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.1.revoke();
                let _ = self.0.shutdown(Shutdown::Both);
            }
        }
        let guard = Guard(stream.try_clone()?, stop.clone());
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
                    let req = match rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(req) => req,
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    };
                    let cancel = || {
                        stop.stopped()
                            || req.cancelled.load(Ordering::Acquire)
                            || now().saturating_sub(req.since) >= Duration::from_secs(5)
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
                    if let Some(value) = reply {
                        broker.check(w)?;
                        let mut slot = active.lock().map_err(|_| Error::Denied)?;
                        send(
                            &mut stream,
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
