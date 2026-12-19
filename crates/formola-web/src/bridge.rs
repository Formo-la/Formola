//! Explicit trusted-host previews. These return reviewable text and commands.
//! No clipboard, network, automatic action or durable receipt.
use super::*;
use crate::directory::Review;
use formola_core::{IssueId, Revision, preview::CopyMode};

#[wasm_bindgen]
impl Engine {
    pub fn removable_sample(&self) -> bool {
        self.complete().is_ok_and(|s| {
            s.is_sample()
                && s.is_owner()
                && s.query(&Context::local("", 0), "workspace.status", &json!({}))
                    .is_ok_and(|v| v["sync"] == "off")
        })
    }

    /// Omit history_limit for Markdown. A positive 1..=100 requests ForAI.
    pub fn copy_preview(
        &self,
        issue: &str,
        expected: &str,
        view_sequence: &str,
        history_limit: Option<f64>,
    ) -> Result<String> {
        let sequence = view_sequence.parse::<u64>().map_err(|_| "invalid")?;
        if sequence.to_string() != view_sequence {
            return Err("invalid".into());
        }
        let mode = match history_limit {
            None => CopyMode::Markdown,
            Some(n) if (1.0..=100.0).contains(&n) && n.fract() == 0.0 => CopyMode::ForAi {
                history_limit: n as u8,
            },
            _ => return Err("invalid".into()),
        };
        let ctx = Context::local("", 0);
        let id = IssueId::parse(issue).map_err(code)?;
        let rev = Revision::parse(expected).map_err(code)?;
        let preview=match &self.0{
            View::Complete(s)=>s.copy_preview(&ctx,&id,&rev,sequence,mode),
            View::Browse(s,_,Some(p)) if matches!(&p.review,Some(Review::Copy(target,history)) if target==issue && (*history || history_limit.is_none()))=>s.copy_preview(&ctx,&id,&rev,sequence,mode),
            _=>return Err("read_only".into()),
        }.map_err(code)?;
        Ok(
            json!({"text":preview.text, "provisional":preview.provisional,
            "historyTruncated":preview.history_truncated})
            .to_string(),
        )
    }

    /// Confirmed local actions only. The caller must issue every returned
    /// command independently under its original conditional parameters.
    pub fn prepare_undo(&self, request: &[u8]) -> Result<String> {
        let value = protocol::decode(request).map_err(|e| e.code())?;
        let ctx = Context::local("", 0);
        let result=match &self.0{
            View::Complete(s)=>s.prepare_undo(&ctx,&value),
            View::Browse(s,_,Some(p)) if matches!(&p.review,Some(Review::Undo(original)) if original==request)=>s.prepare_undo(&ctx,&value),
            _=>return Err("read_only".into()),
        }.map_err(code)?;
        Ok(result.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u32) -> String {
        format!("00000000-0000-4000-8000-{n:012x}")
    }

    #[test]
    fn explicit_previews_check_head_limits_and_duplicate_input_keys() {
        let mut state = State::new(&id(1), "Core", &id(2), &id(3), &id(4)).unwrap();
        let create = json!({"incarnation":id(4),"op":id(6),"issue":id(5),"fields":{"title":"Review","body":"draft"}});
        state
            .apply(&Context::local(&id(7), 0), "issue.create", &create)
            .unwrap();
        let edit = json!({"incarnation":id(4),"op":id(8),"issue":id(5),"expected":id(7),"patch":{"status":"done"}});
        state
            .apply(&Context::local(&id(9), 0), "issue.update", &edit)
            .unwrap();
        let browse = Engine(View::Browse(
            Segment::read(state.snapshot().unwrap()).unwrap(),
            2,
            None,
        ));
        assert_eq!(
            browse.copy_preview(&id(5), &id(9), "2", None).unwrap_err(),
            "read_only"
        );
        let engine = Engine(View::Complete(state));
        let result = engine.copy_preview(&id(5), &id(9), "2", None).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&result).unwrap(),
            json!({"text":"# Review\n\ndraft\n","provisional":false,"historyTruncated":false})
        );
        let ai = engine.copy_preview(&id(5), &id(9), "2", Some(1.0)).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&ai).unwrap()["historyTruncated"],
            true
        );
        assert_eq!(
            engine.copy_preview(&id(5), &id(9), "1", None).unwrap_err(),
            "stale"
        );
        assert_eq!(
            engine.copy_preview(&id(5), &id(9), "02", None).unwrap_err(),
            "invalid"
        );
        assert_eq!(
            engine
                .copy_preview(&id(5), &id(9), "2", Some(101.0))
                .unwrap_err(),
            "invalid"
        );
        let request =
            json!({"incarnation":id(4),"items":[{"issue":id(5),"original":id(8),"op":id(11)}]});
        let undo = engine.prepare_undo(request.to_string().as_bytes()).unwrap();
        let result: Value = serde_json::from_str(&undo).unwrap();
        assert_eq!(
            result["items"][0]["command"]["params"]["patch"],
            json!({"status":"todo"})
        );
        let duplicate = request.to_string().replacen('{', r#"{"items":[],"#, 1);
        assert_eq!(
            engine.prepare_undo(duplicate.as_bytes()).unwrap_err(),
            "invalid"
        );
    }
}
