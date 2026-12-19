//! Atomic delegation accounting for a trusted local broker. A debit never
//! creates permission. The caller verifies a supervised, unexpired grant.
use super::*;
use formola_core::fingerprint;

#[derive(Clone, Copy)]
pub(super) struct Grant<'a> {
    pub(super) command: bool,
    id: &'a str,
    op: &'a str,
}
pub(super) enum Prepared {
    Retry(Value),
    Submit(Value),
}

impl Workspace {
    /// Trusted controller only. Verify the active broker, proposal ID, exact
    /// projection and human decision first. The decision is a person edit,
    /// never a new capability granted to the peer.
    pub fn apply_reviewed(&mut self, p: &Value, cancel: &dyn Fn() -> bool) -> Result<Value> {
        self.write("issue.update", p, cancel, Source::Reviewed)
    }

    /// Dispatch only after the broker has verified the projection, active peer,
    /// declared purpose, expected issue and grant. The final cancellation
    /// predicate must cover expiry, controller loss and revocation.
    pub fn delegate(
        &mut self,
        grant: &str,
        peer_op: &str,
        method: &str,
        p: &Value,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Value> {
        if !valid_id(grant) || !valid_id(peer_op) {
            return Err(Error::invalid());
        }
        let (command, method) = match method {
            "session.progress" => (true, "comment.create"),
            "session.review" => (true, "issue.update"),
            "comment.create" | "issue.update" => (false, method),
            _ => return Err(Error::denied()),
        };
        let g = Grant {
            command,
            id: grant,
            op: peer_op,
        };
        self.write(method, p, cancel, Source::Grant(g))
    }

    /// Compact local audit of committed effects. Never send this projection
    /// across a delegation channel. No descriptions, paths or credentials.
    pub fn delegation_log(&self, grant: &str) -> Result<Value> {
        if !valid_id(grant) {
            return Err(Error::invalid());
        }
        self.read(|db, header| {
            let mut statement = db.prepare(
                "SELECT * FROM delegations WHERE grant_id=? AND principal=?
                 ORDER BY committime,internal_op",
            )?;
            let mut rows = statement.query(params![grant, header.person()])?;
            let mut values = Vec::new();
            while let Some(row) = rows.next()? {
                let receipt = checked_receipt(db, header, row)?;
                values.push(json!({"grant":grant,"op":receipt["op"],
                    "internal_op":row.get::<_,String>("internal_op")?,
                    "committime":row.get::<_,u64>("committime")?.to_string(),
                    "issue":row.get::<_,String>("issue")?,"principal":header.person(),
                    "revision":receipt["revision"],"method":row.get::<_,String>("method")?,
                    "outcome":"committed"}));
            }
            Ok(Value::Array(values))
        })
    }

    /// Local controller lookup. Never expose this to an expired remote grant.
    pub fn delegated_receipt(&self, grant: &str, peer_op: &str) -> Result<Value> {
        if !valid_id(grant) || !valid_id(peer_op) {
            return Err(Error::invalid());
        }
        self.read(|db, header| {
            let mut statement = db.prepare(FIND)?;
            let mut rows = statement.query(params![grant, peer_op, header.person()])?;
            let row = rows.next()?.ok_or_else(|| Error::new("absent"))?;
            checked_receipt(db, header, row)
        })
    }
}

const FIND: &str = "SELECT * FROM delegations WHERE grant_id=? AND peer_op=? AND principal=?";

/// Reconstruct the permitted projection from the internal operation. The
/// compact audit can outlive receipt compaction after joining a shared space.
/// In a grant-eligible space an absent authority record is always damage.
fn checked_receipt(
    db: &Connection,
    header: &formola_core::Segment,
    row: &rusqlite::Row<'_>,
) -> Result<Value> {
    let op: String = row.get("peer_op")?;
    let internal: String = row.get("internal_op")?;
    let issue: String = row.get("issue")?;
    let method: String = row.get("method")?;
    let comment: Option<String> = row.get("peer_comment")?;
    let internal_comment: Option<String> = row.get("internal_comment")?;
    let stored: Value =
        serde_json::from_slice(&row.get::<_, Vec<u8>>("receipt")?).map_err(|_| Error::storage())?;
    let valid = match method.as_str() {
        "issue.update" => comment.is_none() && internal_comment.is_none(),
        "comment.create" => {
            comment.as_deref().is_some_and(valid_id)
                && internal_comment.as_deref().is_some_and(valid_id)
        }
        _ => false,
    };
    if !valid
        || !valid_id(&op)
        || !valid_id(&internal)
        || !valid_id(&issue)
        || row.get::<_, String>("effect")? != effect(&method)
        || !stored["revision"].as_str().is_some_and(valid_id)
        || !stored["changed"].is_array()
    {
        return Err(Error::storage());
    }
    let authority = if let Some(record) = pages::lookup(db, "receipt", &internal)? {
        let mut rows = pages::base(db)?;
        rows.push(record);
        let segment = formola_core::Segment::read(rows).map_err(|_| Error::storage())?;
        let params = json!({"op":internal});
        let receipt = [Context::delegated("", 0), Context::command("", 0)]
            .iter()
            .find_map(|ctx| segment.query(ctx, "operation.get", &params, 0).ok())
            .ok_or_else(Error::storage)?;
        if receipt["op"] != internal
            || receipt["issue"] != issue
            || receipt["comment"].as_str() != internal_comment.as_deref()
        {
            return Err(Error::storage());
        }
        receipt
    } else if !header.can_delegate() {
        stored.clone()
    } else {
        return Err(Error::storage());
    };
    let mut permitted = json!({"op":op, "revision":authority["revision"],
        "changed":authority["changed"], "durability":"local"});
    if let Some(comment) = comment {
        permitted["comment"] = json!(comment);
    }
    if permitted != stored {
        return Err(Error::storage());
    }
    Ok(permitted)
}

fn effect(method: &str) -> &'static str {
    if method == "issue.update" {
        "review"
    } else {
        "progress"
    }
}

impl Grant<'_> {
    fn digest(&self, method: &str, p: &Value) -> Result<String> {
        Ok(fingerprint(
            method,
            &json!({"grant":self.id,"command":self.command,"intent":p}),
        )?)
    }

    pub(super) fn prepare(
        &self,
        db: &Connection,
        s: &formola_core::Segment,
        method: &str,
        p: &Value,
    ) -> Result<Prepared> {
        let issue = p["issue"]
            .as_str()
            .filter(|id| valid_id(id))
            .ok_or_else(Error::invalid)?;
        let mut statement = db.prepare(FIND)?;
        let mut rows = statement.query(params![self.id, self.op, s.person()])?;
        if let Some(row) = rows.next()? {
            if row.get::<_, String>("fingerprint")? != self.digest(method, p)? {
                return Err(Error::new("op_reused"));
            }
            return Ok(Prepared::Retry(checked_receipt(db, s, row)?));
        }
        let (wrong,used):(bool,usize)=db.query_row("SELECT EXISTS(SELECT 1 FROM delegations WHERE grant_id=?1 AND (issue!=?2 OR principal!=?3)),(SELECT count(*) FROM delegations WHERE grant_id=?1 AND effect=?4)",params![self.id,issue,s.person(),effect(method)],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let mut mapped = p.clone();
        if wrong || p.get("op").is_some() || p.get("incarnation").is_some() {
            return Err(Error::denied());
        }
        match method {
            "issue.update" if used == 0 && p["patch"] == json!({"status":"review"}) => {}
            "comment.create" if p["comment"].as_str().is_some_and(valid_id) => {
                if db
                    .prepare("SELECT 1 FROM delegations WHERE grant_id=? AND peer_comment=?")?
                    .exists(params![self.id, p["comment"].as_str()])?
                {
                    return Err(Error::new("op_reused"));
                }
                if used >= 3 {
                    return Err(Error::denied());
                }
                mapped["comment"] = json!(random());
            }
            _ => return Err(Error::denied()),
        }
        mapped["op"] = json!(random());
        mapped["incarnation"] = json!(s.incarnation());
        Ok(Prepared::Submit(mapped))
    }

    pub(super) fn record(
        &self,
        db: &Connection,
        s: &formola_core::Segment,
        method: &str,
        p: &Value,
        receipt: &mut Value,
    ) -> Result<()> {
        let original = receipt["op"]
            .as_str()
            .ok_or_else(Error::storage)?
            .to_owned();
        let internal_comment = receipt["comment"].as_str().map(str::to_owned);
        let issue = p["issue"].as_str().ok_or_else(Error::invalid)?;
        *receipt = json!({"op":self.op,"revision":receipt["revision"],"durability":"local","changed":receipt["changed"]});
        if method == "comment.create" {
            receipt["comment"] = p["comment"].clone();
        }
        db.execute("INSERT INTO delegations(grant_id,peer_op,principal,issue,effect,fingerprint,internal_op,method,committime,peer_comment,internal_comment,receipt)
          VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",params![self.id,self.op,s.person(),issue,effect(method),self.digest(method,p)?,original,method,clock()?,p["comment"].as_str(),internal_comment,serde_json::to_vec(receipt).map_err(|_|Error::storage())?])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Workspace, Value) {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(&dir.path().join("db"), "Core").unwrap();
        let issue = random();
        let first = w
            .execute(
                "issue.create",
                &json!({
                    "issue":issue, "op":random(), "incarnation":w.incarnation(),
                    "fields":{"title":"Synthetic"}
                }),
                &|| false,
            )
            .unwrap();
        let args = json!({"issue":issue,"expected":first["revision"],"patch":{"status":"review"}});
        (dir, w, args)
    }

    #[test]
    fn scoped_effects_match_the_full_reducer_without_unrelated_records() {
        let (_dir, mut w, review) = fixture();
        for _ in 0..64 {
            w.execute(
                "issue.create",
                &json!({"op":random(), "issue":random(),
                "incarnation":w.incarnation(), "fields":{"title":"Unrelated"}}),
                &|| false,
            )
            .unwrap();
        }
        let mut full = w.state().unwrap();
        let grant = random();
        let mut expected = review["expected"].clone();
        for method in ["issue.update", "comment.create"] {
            let peer = random();
            let mut args = if method == "issue.update" {
                review.clone()
            } else {
                json!({"issue":review["issue"], "expected":expected, "comment":random(), "body":"Progress"})
            };
            pages::RECORD_READS.set(0);
            let result = w.delegate(&grant, &peer, method, &args, &|| false).unwrap();
            assert!(pages::RECORD_READS.get() < 16);
            expected = result["revision"].clone();
            let audit = w.delegation_log(&grant).unwrap();
            let operation = audit
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["op"] == peer)
                .unwrap();
            let internal = operation["internal_op"].as_str().unwrap();
            let receipt = w.receipt(internal).unwrap();
            args["op"] = json!(internal);
            args["incarnation"] = json!(w.incarnation());
            if method == "comment.create" {
                args["comment"] = receipt["comment"].clone();
            }
            let context = Context::delegated(expected.as_str().unwrap(), clock().unwrap());
            let mut reference = full.apply(&context, method, &args).unwrap();
            reference["durability"] = json!("local");
            assert_eq!(receipt, reference);
            let actual = w.state().unwrap().snapshot().unwrap();
            let rows = full.snapshot().unwrap();
            assert_eq!(rows.len(), actual.len());
            for (left, right) in rows.iter().zip(&actual) {
                assert_eq!(left.kind, right.kind);
                assert_eq!(left.id, right.id);
                assert_eq!(left.data, right.data);
            }
        }
    }

    #[test]
    fn audit_retry_and_lookup_require_same_authority() {
        let (_dir, mut w, args) = fixture();
        let (grant, op) = (random(), random());
        let mut r = w
            .delegate(&grant, &op, "session.review", &args, &|| false)
            .unwrap();
        assert_eq!(w.delegated_receipt(&grant, &op).unwrap(), r);
        assert_eq!(
            w.delegation_log(&grant).unwrap()[0]["revision"],
            r["revision"]
        );
        assert_eq!(
            w.delegate(&grant, &op, "issue.update", &args, &|| false)
                .unwrap_err()
                .code(),
            "op_reused"
        );
        // Synthetic torn mapping. Exercise independent projection verification
        // even after the normal dirty-record guard has been satisfied.
        r["revision"] = json!(random());
        w.conn
            .execute(
                "UPDATE delegations SET receipt=? WHERE grant_id=?",
                params![serde_json::to_vec(&r).unwrap(), grant],
            )
            .unwrap();
        sql::clean(&w.conn).unwrap();
        assert_eq!(
            w.delegated_receipt(&grant, &op).unwrap_err().code(),
            "storage"
        );
        assert_eq!(w.delegation_log(&grant).unwrap_err().code(), "storage");
        assert_eq!(
            w.delegate(&grant, &op, "session.review", &args, &|| false)
                .unwrap_err()
                .code(),
            "storage"
        );
    }

    #[test]
    fn reviewed_edits_and_grants_recheck_enrollment_before_commit() {
        let (_dir, mut w, args) = fixture();
        let mut reviewed = args.clone();
        reviewed["op"] = json!(random());
        reviewed["incarnation"] = json!(w.incarnation());
        assert!(w.can_delegate().unwrap());
        let (person, device) = (w.person().to_owned(), w.device().to_owned());
        w.sync_apply(0, b"synthetic", &[], |s| {
            s.bind(&person, &device, "owner", 0)
        })
        .unwrap();
        assert_eq!(
            w.apply_reviewed(&reviewed, &|| false).unwrap_err().code(),
            "denied"
        );
        assert_eq!(
            w.call_github("issue.update", &reviewed, &|| false)
                .unwrap_err()
                .code(),
            "denied"
        );
        let grant = random();
        assert_eq!(
            w.delegate(&grant, &random(), "issue.update", &args, &|| false)
                .unwrap_err()
                .code(),
            "denied"
        );
        assert!(
            w.delegation_log(&grant)
                .unwrap()
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            w.receipt(reviewed["op"].as_str().unwrap())
                .unwrap_err()
                .code(),
            "absent"
        );
    }
}
