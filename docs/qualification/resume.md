# Tracker — final simplification and governance

The owner activated the [exact mandate](simplification-mandate.md) on 19 December 2026 after [the systems checkpoint](https://github.com/Formo-la/Formola/commit/af33b6b7de923be8a8c6e313f5ac2ca1070dbd2e). The deferred notice in that historical file is satisfied. Its [source](https://github.com/Formo-la/Formola/blob/b94d5a28568d5c64327878db45ed7b74843a1765/docs/deferred/02-final-simplification.md) is instructions only. This file is the sole project tracker and continuation. It also works offline.

Ship both generic amendments, adopt the reviewed release, simplify real operations, decide SQLite Wasm with OPFS against IndexedDB on S/M/L, implement the decision, verify and give an honest [client handoff](handoff.md). Keep private main history, original [budgets](../genesis/budgets.md), [contracts](../../contracts/local/v2) and Rust authority. No creative work, migration feature, live integrations, release of product artifacts, deployment, force-push or use of the experimental remediation branch.

## Ownership and state

The systems integration owner controls publication, shared files, pin, storage comparison, browser, build and handoff. Separate writers own Bible, core/store, CLI/Mac, sync and integrations. Use isolated worktrees. Review and integrate one at a time. [Genesis 3](../genesis/README.md) and [the pin](../../governance/bible.lock) govern under CORE-01 to 05, AG, PIN, SE, PRIV, RS, TS and QA, especially ARC-01, ARC-06 and DATA-05. The starting Bible is 4.0.0 at `2f8ce11cd1853f8b848bcc50eb3c79074b17eb61`. The v2 manifest SHA-256 is `daa6b9ad95896c360001fb33bbd0810481ef0bb1096ff848c503246f8d300a5c`.

Both private baselines and the [previous verification](runs/integration.md) were checked. Keep [the hold](closure.md) and [failed browser controls](closure-browser.md). M get, first edit and peak missed their gates. The next independent steps are reviewing the generic amendments, exercising a real persistent worker with the same engine and resolving [systems gaps](closure.md#what-remains). Preserve unrelated key loss detection, receipts and rollback. No new storage decision is implied.

## Recover

Verify `git status -sb`, `git worktree list`, `git log -5`, main ancestry and remote effects before resuming. Inventory staged, unstaged and untracked work. Preserve occupied trees. Resume from the last verified main in a clean checkout if temporary work is missing. Reconcile uncertain writes before retry. Check `git hash-object docs/qualification/simplification-mandate.md` against `cf3a45d06e0bb5fc159a8f098c4ff55ff972a56f`. Run `python3 tools/check.py --graph`, `python3 tools/audit.py --graph` and `python3 tools/ci_test.py`. Use [build instructions](handoff.md#build-a-matching-set) and [fixture commands](closure-browser.md#reproduction). Use synthetic data only. Update this index at verified milestones and before handoff.
