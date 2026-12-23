# Coordinate independent work

| ID | Practice and reason | Evidence |
| --- | --- | --- |
| AG-01 B | Acknowledge the exact revision, relevant IDs and impact before substantive work. State objective, owner, permitted paths, excluded work, prerequisites, acceptance and handoff. A model name cannot establish competence. | H checks a short assignment against the contract and required expertise. M verifies the pin. |
| AG-02 D | Search current issues, branches, code and upstream before starting. Use a separate worktree and branch or isolated checkout per independent writer. A branch alone does not isolate files. | H reviews reuse findings and an ownership map. M compares touched paths and base. |
| AG-03 B | Designate one integration owner. Serialize edits to contracts, migrations, shared manifests, lockfiles, generated outputs and central docs. Assign producer, consumer, test and independent review responsibilities where they apply. | H approves the interface first. M checks shared file diffs, regenerated outputs and downstream fixtures on the combined head. |
| AG-04 B | Recover and integrate without overwriting another contributor. Preserve unfinished work and evidence even when scope changes. | H records the old and new base and outstanding decisions. M reruns affected checks after reconciliation. |
| AG-05 B | Keep substantial work recoverable by another contributor from durable project state. A conversation or running process can disappear before handoff. | H demonstrate recovery from an interrupted task without the original contributor. M resolve the recorded revisions and reproduce a named check in a fresh checkout. |
| PIN-01 B | Use one immutable Bible revision and the project profile at the task's approved base. Cached material is derivative. Installed products have no runtime dependency on governance. | M verifies the entire snapshot against the reviewed pin offline, blocks mismatches, and checks release artifacts for accidental inclusion. |
| PIN-02 B | Review and adopt revisions explicitly. Silent drift breaks reproducibility. | H signs off on scope and migration. M compares changed IDs and retests affected consumers. |

## Size the handoff

For a small routine change by one contributor in one session, keep the objective, base and verification with the change. No tracker is required. Apply AG-05 when work is substantial, spans sessions or involves multiple contributors or agents. Start when that becomes apparent.

Use one discoverable tracker. Prefer an issue if the existing system already routes assignments and reviews. A section in a tracked file works equally well, including offline. Link it from the project entry point. Do not require a hosted service. Let the tracker direct readers to the mandate and coordinator. Keep current execution state in one versioned continuation record. The same file can serve both purposes. The governing revision defines the rules. The approved mandate defines authority. Use immutable implementation references and link to evidence at the tested revisions. The title and field names below are examples.

### Tracker template

- `Tracker — <assignment>`
- Coordinator and integration owner · `<role>`. Repository and authorized branch · `<location>`.
- Exact mandate · `<stable reference with activation, exclusions, acceptance and stop conditions>`.
- Governance and approved base · `<release, commit, profile and contract>`.
- Current state and evidence · `<continuation path and relevant section>`.

### Continuation template

- Ownership · `<responsibility, allowed paths, dependencies, owner and pending approvals>`.
- Verified · `<milestone, immutable implementation revision, fixture, command, observed result and evidence link>`.
- Decisions · `<reason, rejected approaches, useful failures and limits>`.
- Interrupted or uncertain · `<unverified edits, recovery location, pending effects and reconciliation check>`.
- Remaining · `<actionable work, genuine external prerequisites, next safe action, owner and handoff state>`.

Preserve the exact approved scope in a durable, access-controlled project record when the request would otherwise vanish. Keep an authorized copy or immutable repository reference in the checkout for recovery without the issue service. Avoid competing status lists. Update on meaningful changes to scope, decisions, ownership, results or risk, before handoff and when possible before a pause. Mark observations awaiting verification separately from verified results. Omit credentials, private reasoning, transcripts and per-command logs. Keep sensitive evidence under its own access controls. A handoff grants no new authority.

## Integrate and recover

Check active ownership to avoid duplicate work. Isolate independent writers under AG-02. Keep the working context to the entry point, changed contracts, applicable chapters and decisions. Use reviewed fixtures. Refresh the shared contract digest before integration. Route conflicts to the contract owner. Stop adding writers when reviews or shared files are queued.

Use the existing review queue. Build outputs and mutable test stores need per-worker locations. Git objects, refs and some settings remain shared. Inspect `git worktree list --porcelain` and `git status --short --branch`. Use `git worktree add -b change/topic ../topic HEAD` only at a free path allowed by the workspace. Keep the common branch under the integrator. Merge in dependency order, one reviewed head at a time. Retest against the latest base, including transitive consumers. A stale green branch is insufficient.

On discovering an interruption, mark ownership paused. Inventory tracked changes, staged changes and untracked paths. Preserve them in place and record a safe checkpoint with the owner. Never reset, prune, clean or force an occupied tree. Use a fresh checkout to reconstruct from the last verified commit. Recover remaining work by reviewed patch after ownership transfers. Check for duplicate external effects. Release reservations after review.

For a shared contract, assign a single schema and fixture owner, separate production and independent consumer responsibilities, and name the integration owner for migrations and pins. A failing consumer reports the exact input version, expected and observed decisions, permitted side effects and receipt status. Preserve denied and uncertain outcomes. Route contradictory expectations to the rule owner before combining changes.

A replacement verifies the repository, branch, actual head, ancestry, governance and worktree against the tracker before acting. Check for later commits and overlapping ownership. Inspect the recorded evidence. Distinguish a confirmed milestone from later local work. If a patch is inaccessible, mark the gap and recover from the last verified revision. Reconcile a lost response with the authoritative receipt or state before repeating an effect. Confirm ownership, then resume the next authorized step. Resolve conflicting scope before the affected action.

Example review under AG-03 and AG-05. Compare the reviewed base, candidate and actual combined tree. When either input moves, revisit affected decisions and checks. Have an independent reader challenge a consequential boundary with a concrete failing case and inspect the implementation behind any summary. Record the disposition in the existing review. For a changed journey preserve its entry point, intended outcome and what the integrated check established. When work moves between contributors, leave the specific counterexample, how to run it and which costs or guarantees still need verification. Link the evidence once. At a delivery checkpoint distinguish what was tested locally, merged upstream and verified in a distributed artifact. Resolve the revision from repository history and the artifact when available. A moving branch name or successful job alone cannot identify what someone received.

### Check recovery

When adopting or materially changing the convention, interrupt a representative synthetic task. For example, use `Tracker — Preserve blank rows` with a mandate limited to a local export and round trip. Checkpoint the fixture, leave a candidate change unverified and interrupt after a write before its reply. Give an independent replacement only a fresh checkout and the tracker. Repeat with the issue service unavailable, starting at the repository entry point.

Pass when both routes recover the same scope, owner and verified base, distinguish the candidate, check the write before retry, reproduce the fixture and identify the next permitted action. Record the result and any missing context. Reuse a demonstrated route for comparable handoffs. See [coordination evidence](sources.md#simplicity-and-continuity).

## Pin a snapshot

Keep the adoption profile in the project repository. The project commit selects its version. Keep a verified copy of the shared chapters in a separate development-only directory beside a short lock record. This costs space but supports a fresh offline checkout including worktrees. A submodule pins a commit, yet initial materialization needs the object store and worktree handling. A floating link cannot preserve governance.

1. Record the authority URI, release, tag, full commit object ID, local profile path, snapshot path, lock format and digest. Keep the lock and project profile outside the snapshot. From the approved Bible commit copy exactly `README.md`, `BIBLE.md`, `AGENTS.md`, `CHANGES.md` and all tracked files under `chapters/`. Preserve the repository-relative paths. Use `git ls-tree -rz <commit>` and `git cat-file blob <object>` for exact bytes. Treat the cached AGENTS file as instructions for authoring the Bible only. Product onboarding lives at the product root. Refuse links, ambiguous paths, submodules and missing files. Preserve LF bytes regardless of platform.
2. For lock format 2, sort the snapshot-relative UTF-8 file paths by byte order using forward slashes. For each concatenate path bytes, NUL, lowercase ASCII SHA-256 of the file bytes, LF. Record SHA-256 of that concatenation. Compare the exact file set and digest in local preflight and CI. Check the local profile path separately and resolve its chapter links against the pinned snapshot. Compare the profile tree with the approved project base. Route any differences through explicit review before treating them as governing rules. An origin reviewer verifies equivalence to the trusted commit during adoption. A digest alone cannot authenticate its own replacement.
3. Mark the containing directory read-only by convention and identify origin and revision in its adjacent lock. Fix drift by restoring the approved snapshot after preserving changes. Amend the canonical source first. Network access is needed only to acquire missing source objects for an adoption.
4. Release major for incompatible invariant, snapshot or contract changes, minor for compatible rules, patch for clarifications. A change confined to a project profile needs only project review. Propose a source change with evidence, impacted IDs, migration and independent review. Record the release here. Submit a separate product adoption change updating lock, snapshot, onboarding, executable gates and affected behavior together. Keep the previous pin until accepted. Re-scope active tasks explicitly. Revert only with compatible data and code.

## Evidence

Primary sources inspected 2026-12-13. Branch snapshots are identified by content digest in [sources](sources.md). Git documentation establishes isolation limits and pin mechanics. Repository instructions demonstrate scoped reading and testing. Throughput gains remain unmeasured.
