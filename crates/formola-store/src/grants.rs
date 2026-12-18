//! Atomic delegation accounting for a trusted local broker. A debit never
//! creates permission. The caller verifies a supervised, unexpired grant.
use super::*;
use formola_core::fingerprint;
use rusqlite::OptionalExtension;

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
        self.check_file()?;
        let tx = self.conn.unchecked_transaction()?;
        self.identity.check(&tx)?;
        sql::consistent(&tx)?;
        let mut stmt=tx.prepare("SELECT peer_op,internal_op,committime,issue,principal,receipt,method FROM delegations WHERE grant_id=? AND principal=? ORDER BY committime,internal_op")?;
        let mut rows = stmt.query(params![grant, self.person()])?;
        let mut values = Vec::new();
        while let Some(row) = rows.next()? {
            let receipt: Value =
                serde_json::from_slice(&row.get::<_, Vec<u8>>(5)?).map_err(|_| Error::storage())?;
            values.push(json!({"grant":grant,"op":row.get::<_,String>(0)?,
                "internal_op":row.get::<_,String>(1)?,"committime":row.get::<_,u64>(2)?.to_string(),
                "issue":row.get::<_,String>(3)?,"principal":row.get::<_,String>(4)?,
                "revision":receipt["revision"],"method":row.get::<_,String>(6)?,"outcome":"committed"}));
        }
        Ok(Value::Array(values))
    }

    /// Local controller lookup. Never expose this to an expired remote grant.
    pub fn delegated_receipt(&self, grant: &str, peer_op: &str) -> Result<Value> {
        self.check_file()?;
        let tx = self.conn.unchecked_transaction()?;
        self.identity.check(&tx)?;
        sql::consistent(&tx)?;
        let value: Vec<u8> = tx
            .query_row(
                "SELECT receipt FROM delegations WHERE grant_id=? AND peer_op=? AND principal=?",
                params![grant, peer_op, self.person()],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::new("absent"))?;
        serde_json::from_slice(&value).map_err(|_| Error::storage())
    }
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
        s: &State,
        method: &str,
        p: &Value,
    ) -> Result<Prepared> {
        let issue = p["issue"]
            .as_str()
            .filter(|id| valid_id(id))
            .ok_or_else(Error::invalid)?;
        let existing:Option<(String,Vec<u8>)>=db.query_row("SELECT fingerprint,receipt FROM delegations WHERE grant_id=? AND peer_op=? AND principal=?",params![self.id,self.op,s.person()],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        if let Some((old, receipt)) = existing {
            if old != self.digest(method, p)? {
                return Err(Error::new("op_reused"));
            }
            return Ok(Prepared::Retry(
                serde_json::from_slice(&receipt).map_err(|_| Error::storage())?,
            ));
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
        s: &State,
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
