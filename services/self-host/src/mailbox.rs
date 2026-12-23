//! A separate, short-lived rendezvous. Messages carry opaque pairing protocol bytes.
//! Only the operator-issued workspace's current owner can open a mailbox.
use super::*;

/// What a joining device sends instead of a workspace after typing a code.
const UNNAMED: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Serialize, Deserialize)]
struct Mail {
    digest: String,
    peer: Option<String>,
    until: u64,
    count: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    v: u32,
    pub handle: String,
    slot: String,
    index: u32,
}
/// One mailbox call with the credentials that came beside it.
pub struct Call<'a> {
    pub op: &'a str,
    pub bearer: &'a str,
    pub ticket: &'a str,
    pub now: u64,
}
pub fn parse_mail(raw: &[u8]) -> Result<(Request, &[u8])> {
    let n = u32::from_be_bytes(
        raw.get(..4)
            .ok_or(Invalid)?
            .try_into()
            .map_err(|_| Invalid)?,
    ) as usize;
    if !(1..=1024).contains(&n) || n + 4 > raw.len() || raw.len() - n - 4 > 16384 {
        return Err(Invalid);
    }
    let Object(r): Object<Request> = serde_json::from_slice(&raw[4..4 + n]).map_err(|_| Invalid)?;
    if r.v != 1 || !valid(&r.handle, 64) || !valid(&r.slot, 32) || r.index >= 24 {
        return Err(Invalid);
    }
    Ok((r, &raw[n + 4..]))
}
/// `open` lists open mailboxes by the digest of their reference, so that a
/// typed code is enough to find the one it belongs to.
pub fn clear(db: &dyn Records, open: &dyn Records) -> Result<()> {
    if let Some(m) = load::<Mail>(db, "mail/current")? {
        open.delete(&m.digest)?;
    }
    db.clean("mail/")?;
    Ok(())
}
/// Resolve a code that names no workspace. Knowing the reference already
/// proves an invitation, and a wrong one says nothing about any workspace.
pub fn find(open: &dyn Records, call: &Call<'_>, h: &mut Request) -> Result<bool> {
    if h.handle != UNNAMED {
        return Ok(false);
    }
    if call.op != "pair" {
        return Err(Denied);
    }
    let digest = credential(call.ticket)?;
    let (handle, until) = load::<(String, u64)>(open, &digest)?.ok_or(Denied)?;
    if until <= call.now {
        return Err(Denied);
    }
    h.handle = handle;
    Ok(true)
}
/// `found` adds the resolved workspace to the reply.
pub fn run(
    db: &dyn Records,
    open: &dyn Records,
    call: &Call<'_>,
    h: &Request,
    bytes: &[u8],
    found: bool,
) -> Result<Vec<u8>> {
    let Call {
        op,
        bearer,
        ticket,
        now: t,
    } = *call;
    let mut state = load_state(db)?.ok_or(Denied)?;
    if state.retired || state.r#gen < 1 || state.pending.is_some() {
        return Err(Denied);
    }
    let digest = credential(bearer)?;
    let owner = state.owner == h.slot
        && state
            .roster
            .iter()
            .any(|d| d.slot == h.slot && equal(&digest, &d.digest));
    let mut old = load::<Mail>(db, "mail/current")?;
    // A new invitation ends the one before, which its device may have left
    // open when it stopped. An invitation that ran out ends by itself.
    if op == "invite" && owner || old.as_ref().is_some_and(|b| b.until <= t) {
        clear(db, open)?;
        old = None;
    }
    let mut m = match (op, old) {
        ("invite", _) if !owner => return Err(Denied),
        ("invite", _) => Mail {
            digest: credential(ticket)?,
            peer: None,
            until: t + 300,
            count: 0,
        },
        (_, Some(m)) => m,
        (_, None) => return Err(Denied),
    };
    if (op == "send") == bytes.is_empty() || !matches!(op, "send" | "receive") && h.index != 0 {
        return Err(Invalid);
    }
    if op == "pair" {
        if owner
            || m.peer.is_some()
            || state.roster.iter().any(|d| d.slot == h.slot)
            || !equal(&credential(ticket)?, &m.digest)
        {
            return Err(Denied);
        }
        m.peer = Some(hash(format!("{}{}", h.slot, digest).as_bytes()));
    } else if !owner
        && !m
            .peer
            .as_ref()
            .is_some_and(|d| equal(d, &hash(format!("{}{}", h.slot, digest).as_bytes())))
    {
        return Err(Denied);
    }
    state.budgets.admit(&h.slot, op, 0, t)?;
    let k = format!("mail/{}", h.index);
    let result = match op {
        "send" => {
            if h.index == m.count {
                db.set(&k, bytes)?;
                m.count += 1
            } else if h.index > m.count || db.get(&k)?.as_deref() != Some(bytes) {
                return Err(Conflict);
            }
            vec![]
        }
        "receive" => db.get(&k)?.ok_or(Missing)?,
        "abort" => {
            clear(db, open)?;
            vec![]
        }
        "invite" => {
            save(open, &m.digest, &(&h.handle, m.until))?;
            vec![]
        }
        "pair" => vec![],
        _ => return Err(Invalid),
    };
    if op != "abort" {
        save(db, "mail/current", &m)?
    }
    save(db, "state", &state)?;
    let mut reply = json!({"v":1,"index":h.index,"total":m.count,"expires":m.until});
    if found {
        reply["handle"] = json!(h.handle);
    }
    response(reply, &result)
}
