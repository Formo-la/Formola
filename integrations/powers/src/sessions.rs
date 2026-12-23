//! Trusted host only. One session per approved invocation, no global registry,
//! discovery, command parameters on the public protocol, or recoverable grant.
use super::{
    Broker, Channel, Disclosure, Error, Preview, Profile, Result, Stop,
    process::{CommandPlan, command},
    wire,
};
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::Duration,
};
use uuid::Uuid;

/// Bind the literal plan with its preview by ownership. The host displays
/// the disclosure before confirming. Untrusted clients cannot supply plans.
pub struct CommandPreview {
    preview: Preview,
    plan: CommandPlan,
    workspace: Workspace,
}
impl CommandPreview {
    pub fn prepare(
        mut workspace: Workspace,
        peer: &str,
        issue: &str,
        scope: Disclosure,
        plan: CommandPlan,
    ) -> Result<Self> {
        if plan.plain && (scope.review || scope.progress) {
            return Err(Error::Denied);
        }
        let preview = Preview::prepare(&mut workspace, Profile::Command, peer, issue, scope)?;
        Ok(Self {
            workspace,
            preview,
            plan,
        })
    }
    pub fn disclosure(&self) -> Value {
        let mut out = self.preview.disclosure();
        out["command"] = json!(&self.plan);
        out["worktreeWarning"] = json!(
            "Local branch checks can be stale. This tool can push and use your credentials. A new worktree and branch remain for your review."
        );
        if self.plan.plain {
            out["proposals"] = json!(false)
        }
        out
    }
    /// Consume only after explicit local review of these exact facts.
    pub fn approve(self, ttl: Duration) -> Result<Sessions> {
        let broker = self.preview.approve(ttl)?;
        Ok(Sessions {
            stop: broker.stop_handle(),
            expires: broker.expires_at(),
            grant: broker.grant_id().to_owned(),
            issue: broker.snapshot()["issue"].clone(),
            expected: broker.snapshot()["revision"].clone(),
            incarnation: self.workspace.incarnation().into(),
            session: Uuid::new_v4().to_string(),
            op: None,
            state: Arc::new(Mutex::new(json!({"phase":"approved","events":[]}))),
            pending: Some((self.workspace, broker, self.plan)),
            worker: None,
        })
    }
}

struct Monitor<C> {
    controller: C,
    state: Arc<Mutex<Value>>,
}
impl<C: Channel> Channel for Monitor<C> {
    fn launched(&mut self) {
        if let Ok(mut s) = self.state.lock() {
            s["phase"] = json!("working")
        }
        self.controller.launched()
    }
    fn confirm_read(&mut self, disclosure: &Value, cancel: &dyn Fn() -> bool) -> bool {
        self.controller.confirm_read(disclosure, cancel)
    }
    fn draft_pr(&mut self, g: &Value, cancel: &dyn Fn() -> bool) -> Result<()> {
        self.controller.draft_pr(g, cancel)
    }
    fn inspect(&mut self, b: &Broker) -> Option<String> {
        if let Ok(mut s) = self.state.lock() {
            s["events"] = json!(b.events())
        }
        self.controller.inspect(b)
    }
    fn decision(&mut self, op: &str, r: Result<Value>) {
        self.controller.decision(op, r)
    }
}

type Pending = (Workspace, Broker, CommandPlan);

pub struct Sessions {
    stop: Stop,
    expires: u64,
    grant: String,
    issue: Value,
    expected: Value,
    incarnation: String,
    session: String,
    op: Option<String>,
    pending: Option<Pending>,
    state: Arc<Mutex<Value>>,
    worker: Option<JoinHandle<()>>,
}

impl Sessions {
    /// Trusted controller access. Never send to a peer.
    pub fn grant_id(&self) -> &str {
        &self.grant
    }
    pub fn expires_at(&self) -> u64 {
        self.expires
    }
    pub fn stop_handle(&self) -> Stop {
        self.stop.clone()
    }
    /// Enable only after a separate review of the exact GitHub draft intent.
    pub fn permit_draft(&mut self) -> Result<()> {
        let (_, b, p) = self.pending.as_mut().ok_or(Error::Denied)?;
        if p.plain {
            return Err(Error::Denied);
        }
        b.permit_draft()
    }
    /// Local v2 session.start. Duplicate identical starts return the
    /// original identifier. Replacing authority or intent is forbidden.
    pub fn start(&mut self, p: &Value, controller: impl Channel + Send + 'static) -> Result<Value> {
        let op = wire::uuid(&p["op"])?;
        if !wire::fields(p, &["grant", "op", "issue", "incarnation", "expected"], &[])
            || p["grant"] != self.grant
            || p["incarnation"] != self.incarnation
            || p["issue"] != self.issue
            || p["expected"] != self.expected
        {
            return Err(Error::Denied);
        }
        let id = json!({"session":self.session});
        if let Some(known) = &self.op {
            return if known == op {
                Ok(id)
            } else {
                Err(Error::Denied)
            };
        }
        let (mut w, b, plan) = self.pending.take().ok_or(Error::Denied)?;
        b.unchanged(&mut w, &|| !b.active())?;
        let grant = self.grant.clone();
        let state = self.state.clone();
        state.lock().map_err(|_| Error::Denied)?["phase"] = json!("starting");
        self.worker=Some(thread::Builder::new().name("formola-session".into()).spawn(move||{
            let mut monitor=Monitor{state:state.clone(),controller};
            let result=command(&mut w,b,&plan,&mut monitor);
            if let Ok(mut s)=state.lock(){
                s["phase"]=json!("ended");
                s["exit"]=match result{
                    Ok(exit)=>json!({"code":exit.code,"diagnosticBytesDiscarded":exit.log_bytes_discarded,
                        "detachedProcessesPossible":exit.detached_processes_possible,
                        "channelError":exit.channel.err().map(Error::code)}),
                    Err(e)=>json!({"error":e.code(),"checkWorktree":true}),
                };
                s["committed"]=match w.delegation_log(&grant){Ok(rows)=>rows,Err(_)=>json!({"outcome":"unknown"})};
            }
        })?);
        self.op = Some(op.into());
        Ok(id)
    }
    fn identify(&self, p: &Value) -> Result<()> {
        if self.op.is_none() || p["session"] != self.session {
            return Err(Error::Denied);
        }
        Ok(())
    }
    /// Local v2 session.get. Events contain only sanitized effects, never
    /// process output. One bounded page covers the complete grant.
    pub fn get(&self, p: &Value) -> Result<Value> {
        self.identify(p)?;
        if !wire::fields(p, &["session"], &[]) {
            return Err(Error::Invalid);
        }
        let mut out = self.state.lock().map_err(|_| Error::Denied)?.clone();
        out["session"] = json!(self.session);
        out["stopped"] = json!(self.stop.stopped());
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) && out["phase"] != "ended" {
            out["phase"] = json!("unknown")
        }
        Ok(out)
    }
    /// Local v2 session.stop. Acknowledge admission closure immediately.
    /// Recheck get for termination and actual commits.
    pub fn stop(&self, p: &Value) -> Result<Value> {
        self.identify(p)?;
        if !wire::fields(p, &["session", "incarnation", "op"], &[])
            || p["incarnation"] != self.incarnation
            || wire::uuid(&p["op"]).is_err()
        {
            return Err(Error::Denied);
        }
        self.stop.revoke();
        Ok(json!({"session":self.session,"stopped":true}))
    }
}
impl Drop for Sessions {
    fn drop(&mut self) {
        self.stop.revoke();
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
    }
}
