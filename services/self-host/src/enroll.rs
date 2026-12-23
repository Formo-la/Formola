//! A single sealed request and answer per workspace. The link is not a grant.
//! Only a successful owner cut allows the enrolled device to get its answer.
use super::*;

pub(super) const KEY: &str = "enrollment";
#[derive(Deserialize)]
pub(super) struct Request {
    pub(super) handle: String,
    ticket: String,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Action {
    Open { owner: String, expires: u64 },
    Inspect { owner: String },
    Deliver { owner: String, payload: String },
    Close { owner: String },
    Apply { slot: String, payload: String },
    Check { slot: String },
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    ticket: String,
    expires: u64,
    r#gen: u32,
    claim: Option<Claim>,
}
#[derive(Serialize, Deserialize)]
struct Claim {
    slot: String,
    digest: String,
    request: String,
    reply: Option<String>,
}

pub(super) fn parse(body: &[u8]) -> Result<Request> {
    if body.len() > HEADER {
        return Err(Capacity);
    }
    let Object(r): Object<Request> = serde_json::from_slice(body).map_err(|_| Invalid)?;
    if !valid(&r.handle, 64) || !valid(&r.ticket, 64) {
        return Err(Invalid);
    }
    if let Action::Apply { payload, .. } | Action::Deliver { payload, .. } = &r.action
        && (!(1..=12000).contains(&payload.len())
            || !payload
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    {
        return Err(Invalid);
    }
    Ok(r)
}

/// On expiry, commit the erasure but return no reply to the caller.
pub(super) fn run(
    db: &dyn Records,
    r: &Request,
    bearer: &str,
    now: u64,
) -> Result<Option<Vec<u8>>> {
    use Action::*;
    let mut state = load_state(db)?.ok_or(Denied)?;
    if state.retired || state.r#gen == 0 {
        return Err(Denied);
    }
    let proof = credential(bearer)?;
    let (slot, owner) = match &r.action {
        Open { owner, .. } | Inspect { owner } | Deliver { owner, .. } | Close { owner } => {
            (owner, true)
        }
        Apply { slot, .. } | Check { slot } => (slot, false),
    };
    if !valid(slot, 32) {
        return Err(Invalid);
    }
    if owner
        && (*slot != state.owner
            || !state
                .roster
                .iter()
                .any(|d| d.slot == *slot && equal(&d.digest, &proof)))
    {
        return Err(Denied);
    }
    let ticket = credential(&r.ticket)?;
    let old = load::<Envelope>(db, KEY)?;
    let same = old.as_ref().is_some_and(|m| equal(&ticket, &m.ticket));
    let writes = u32::from(!matches!(r.action, Inspect { .. } | Check { .. }));
    state.budgets.admit(slot, "enroll", writes, now)?;
    let mut response = json!({});
    match &r.action {
        Open { expires, .. } => {
            if *expires <= now || *expires - now > 604800 {
                return Err(Denied);
            }
            if same {
                if old.is_none_or(|m| m.expires != *expires) {
                    return Err(Denied);
                }
            } else {
                if state.pending.is_some() {
                    return Err(Denied);
                }
                if state.roster.len() >= state.window() as usize {
                    return Err(Capacity);
                }
                save(
                    db,
                    KEY,
                    &Envelope {
                        ticket,
                        expires: *expires,
                        r#gen: state.r#gen,
                        claim: None,
                    },
                )?;
            }
        }
        Close { .. } => {
            if old.is_some() && !same {
                return Err(Denied);
            }
            db.delete(KEY)?;
        }
        action => {
            let mut m = old.filter(|_| same).ok_or(Denied)?;
            if m.expires <= now {
                db.delete(KEY)?;
                return Ok(None);
            }
            let member = m.claim.as_ref().is_some_and(|c| {
                state
                    .roster
                    .iter()
                    .any(|d| d.slot == c.slot && equal(&d.digest, &c.digest))
            });
            if state.r#gen != m.r#gen && !member {
                return Err(Denied);
            }
            match (action, &mut m.claim) {
                (Inspect { .. }, None) => {}
                (Inspect { .. }, Some(c)) => response = json!({"payload":c.request}),
                (Deliver { payload, .. }, Some(c)) if member && state.pending.is_none() => {
                    if c.reply.is_none() {
                        c.reply = Some(payload.clone());
                        save(db, KEY, &m)?;
                    }
                }
                (Apply { payload, .. }, None)
                    if state.pending.is_none()
                        && !state
                            .roster
                            .iter()
                            .any(|d| d.slot == *slot || equal(&d.digest, &proof)) =>
                {
                    m.claim = Some(Claim {
                        slot: slot.clone(),
                        digest: proof,
                        request: payload.clone(),
                        reply: None,
                    });
                    save(db, KEY, &m)?;
                }
                (Apply { .. } | Check { .. }, Some(c))
                    if c.slot == *slot && equal(&c.digest, &proof) =>
                {
                    if matches!(action, Check { .. })
                        && let Some(payload) = &c.reply
                    {
                        response = json!({"payload":payload});
                    }
                }
                _ => return Err(Denied),
            }
        }
    }
    save(db, "state", &state)?;
    serde_json::to_vec(&response).map(Some).map_err(|_| Storage)
}
