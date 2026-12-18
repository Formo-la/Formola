# Coordinate independent work

| ID | Practice and reason | Evidence |
| --- | --- | --- |
| AG-01 B | Acknowledge the exact revision, relevant IDs and impact before substantive work. State objective, owner, permitted paths, excluded work, prerequisites, acceptance and handoff. A model name cannot establish competence. | H checks a short assignment against the contract and required expertise. M verifies the pin. |
| AG-02 D | Search current issues, branches, code and upstream before starting. Use a separate worktree and branch or isolated checkout per independent writer. A branch alone does not isolate files. | H reviews reuse findings and an ownership map. M compares touched paths and base. |
| AG-03 B | Designate one integration owner. Serialize edits to contracts, migrations, shared manifests, lockfiles, generated outputs and central docs. Divide one issue by producer, consumer, tests and independent review. | H approves the interface first. M checks shared file diffs, regenerated outputs and downstream fixtures on the combined head. |
| AG-04 B | Recover and integrate without overwriting another contributor. Preserve unfinished work and evidence even when scope changes. | H records the old and new base and outstanding decisions. M reruns affected checks after reconciliation. |
| PIN-01 B | Use one immutable Bible revision and the project profile at the task's approved base. Cached material is derivative. Installed products have no runtime dependency on governance. | M verifies the entire snapshot against the reviewed pin offline, blocks mismatches, and checks release artifacts for accidental inclusion. |
| PIN-02 B | Review and adopt revisions explicitly. Silent drift breaks reproducibility. | H signs off on scope and migration. M compares changed IDs and retests affected consumers. |

## Run a short task

Record a single issue with one row per responsibility. Include base commit, allowed files, contract digest, test command, integration owner and state. Work against reviewed fixtures. Keep the working context to the entry point, changed contracts, applicable chapters and decisions. Link long evidence. Refresh the contract digest before integration. A clash goes back to the contract owner. Stop adding writers when reviews or shared files are queued.

Use Git worktrees and the existing review queue. Build outputs and mutable test stores need per-worker locations. Git objects, refs and some settings remain shared. Inspect `git worktree list --porcelain` and `git status --short --branch`. Use `git worktree add -b change/topic ../topic HEAD` only at a free path allowed by the workspace. Keep the common branch under the integrator. Merge in dependency order, one reviewed head at a time. Retest against the latest base, including transitive consumers. A stale green branch is insufficient.

On interruption mark ownership paused. Inventory tracked changes, staged changes and untracked paths. Preserve them in place and record a safe checkpoint with the owner. Never reset, prune, clean or force an occupied tree. Use a fresh checkout to reconstruct from the last confirmed commit. Recover remaining work by reviewed patch after ownership transfers. Check for duplicate external effects. Release reservations after review.

For a shared contract, assign a single schema and fixture owner, separate production and independent consumer responsibilities, and name the integration owner for migrations and pins. A failing consumer reports the exact input version, expected and observed decisions, permitted side effects and receipt status. Preserve denied and uncertain outcomes. Route contradictory expectations to the rule owner before combining changes.

A handoff contains purpose, revision, paths, contract changes, commands and observations, remaining uncertainty, pending effects and next owner. A reviewer should be able to reproduce a failure without the previous chat.

## Pin a snapshot

Keep the adoption profile in the project repository. The project commit selects its version. Keep a verified copy of the shared chapters in a separate development-only directory beside a short lock record. This costs space but supports a fresh offline checkout including worktrees. A submodule pins a commit, yet initial materialization needs the object store and worktree handling. A floating link cannot preserve governance.

1. Record the authority URI, release, tag, full commit object ID, local profile path, snapshot path, lock format and digest. Keep the lock and project profile outside the snapshot. From the approved Bible commit copy exactly `README.md`, `BIBLE.md`, `AGENTS.md`, `CHANGES.md` and all tracked files under `chapters/`. Preserve the repository-relative paths. Use `git ls-tree -rz <commit>` and `git cat-file blob <object>` for exact bytes. Treat the cached AGENTS file as instructions for authoring the Bible only. Product onboarding lives at the product root. Refuse links, ambiguous paths, submodules and missing files. Preserve LF bytes regardless of platform.
2. For lock format 2, sort the snapshot-relative UTF-8 file paths by byte order using forward slashes. For each concatenate path bytes, NUL, lowercase ASCII SHA-256 of the file bytes, LF. Record SHA-256 of that concatenation. Compare the exact file set and digest in local preflight and CI. Check the local profile path separately and resolve its chapter links against the pinned snapshot. Compare the profile tree with the approved project base. Route any differences through explicit review before treating them as governing rules. An origin reviewer verifies equivalence to the trusted commit during adoption. A digest alone cannot authenticate its own replacement.
3. Mark the containing directory read-only by convention and identify origin and revision in its adjacent lock. Fix drift by restoring the approved snapshot after preserving changes. Amend the canonical source first. Network access is needed only to acquire missing source objects for an adoption.
4. Release major for incompatible invariant, snapshot or contract changes, minor for compatible rules, patch for clarifications. A change confined to a project profile needs only project review. Propose a source change with evidence, impacted IDs, migration and independent review. Record the release here. Submit a separate product adoption change updating lock, snapshot, onboarding, executable gates and affected behavior together. Keep the previous pin until accepted. Re-scope active tasks explicitly. Revert only with compatible data and code.

## Evidence

Primary sources inspected 2026-12-13. Branch snapshots are identified by content digest in [sources](sources.md). Git documentation establishes isolation limits and pin mechanics. Repository instructions demonstrate scoped reading and testing. Throughput gains remain unmeasured.
