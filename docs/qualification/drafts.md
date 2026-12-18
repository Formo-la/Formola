# Private recovery for in-place editing

[DATA-09](../genesis/storage.md) applies to title and description. The [Rust draft](../../crates/formola-core/src/draft.rs) retains partial input, decides whether to arm an update and reconciles the receipt. Each host supplies private storage, current local identity, the initial issue and verified receipt bytes. A recovery checkpoint does **not** advance the workspace head, issue a local save receipt or authorize dispatch.

## Host calls

Use [Workspace::edit_draft](../../crates/formola-store/src/draft.rs) for a trusted native host, `formola draft --workspace UUID --json` for a trusted process, or [editDraft](../../apps/web/src/client.ts) for an open browser client. The process requires one LF-terminated JSON object on stdin and returns a fresh envelope ID. The browser takes UTF-8 bytes and returns a typed result. No local-v2 request method, delegated channel, HTTP endpoint, shell restoration record or replicated row carries the checkpoint.

Every command includes `v` equal to 1, `action`, `incarnation` and `issue`. Both identifiers are lowercase canonical UUIDv4. All changing actions include the current `generation` from a prior successful call. Only an initial input supplies explicit null. A stale generation cannot replace a newer one, including across tabs or helper processes. On timeout, cancellation or loss of the checkpoint reply, read the same issue before attempting another change. A missing recovery entry is never evidence of a workspace commit.

| Action | Additional fields and behavior |
| --- | --- |
| `read` | No generation. Return `{generation, draft}`, both null if absent. Otherwise the draft exposes `base`, `title`, `body`, `composing` field names, exact `pending` parameters or null, `settled` and an optional `group`. |
| `input` | Supply `base` revision, `field` of `title` or `body`, full `text`, `composing` boolean and `editedAt`. Optionally supply a fresh UUIDv4 `session` shared across adjacent edits in one editing session. The first input needs the current live issue and matching revision. Subsequent input retains that base until the caller's own matching receipt advances it. |
| `submit` | Supply `field`, `trigger` of `blur`, `enter`, `pause` or `close`, `now` and a fresh `op` UUIDv4. Only dispatch `issue.update` when the returned pending op matches that fresh ID. Preserve all parameters exactly. With composition active, early pause, Enter on a body or another in-flight operation, no new operation arms. |
| `acknowledge` | Supply `op`. The adapter reads the durable receipt and Rust checks actor, source, intent fingerprint, op, issue, field and revision. A missing receipt can mean that a writer is still running. Keep the pending intent. A stored receipt with different intent cannot confirm this draft. |
| `rejected` | Supply `op` only after a known unchanged outcome. An absent receipt alone does not authorize this action. A matching durable receipt blocks rejection. Restore the submitted input unless escaped or superseded. |
| `escape` | Supply `field`. Restore the confirmed display for that field. Keep any already armed operation for reconciliation. |
| `discard` | Remove the checkpoint after deliberate discard or when finished with a settled session. An outstanding operation blocks discard. |

On the browser, `commitDraft(client, workspace, trigger, signal)` combines the explicit trigger, a single normal workspace request when eligible, and receipt reconciliation. Supply `incarnation`, `issue`, `generation`, `field`, `trigger` and `now`. The host allocates a new op. A successful call may still return an unsettled draft. A newer generation during dispatch requires rereading and reconciliation of the same op. Never advance navigation on a pending or unsuccessful result.

Use canonical unsigned decimal millisecond strings from one monotonic clock. A pause triggers after 2,000 ms. After a restart, restart the timer from fresh input. Composition is retained verbatim until an explicit input event ends it. Preserve the local text on any failure. On stale or conflicted edits compare the current issue and alternatives with the saved text before explicitly starting another session. Do not silently rebase. A controlled close waits for confirmation or deliberate discard. Checkpoint in the background and coalesce queued input. Forced exit can lose events that have not reached durable completion. No unload handler, automatic timer or visual control is installed.

For grouped history, supply the same session only during a continuous edit. Rotate it on navigation, recovery, conflict resolution or another actor. The optional `group` holds `session`, `field`, `before`, `after`, `op` and `sequence` for the latest contiguous confirmed edits. Grouping preserves every individual operation and its ordinal zero. Undo is a new update under current rights with a new op, the confirmed base as expected revision and the group's previous value as patch. The checkpoint is a temporary session record. It does not rebuild historical groups after explicit discard.

## Storage and limits

The private checkpoint binds workspace, incarnation, person, device and issue. Verify the checksum and exact canonical form on every recovery. Rust rebuilds pending intent through the normal submit rules. The checksum detects accidental damage and substitutions across keys. A hostile process with the user's privileges or malicious same-origin script can defeat this protection. Drafts contain plaintext, including previous values, in the local trust boundary. They are excluded from workspace exports, backups, grants, synchronization and shell restoration. Release settled entries when leaving a session.

Native storage serializes checkpoint changes under a private lock and synchronizes a temporary file before atomic replacement and directory sync on Unix. A crash before rename may leave a private temporary file. A failed post-rename sync has an uncertain outcome. The [browser adapter](../../apps/web/src/drafts.ts) checks and installs each generation in one strict IndexedDB transaction. Only transaction completion is success. Browser eviction and explicit site-data clearing can remove local recovery.

Up to 64 private entries per workspace incarnation, each at most 512 KiB, are permitted. A command uses the normal 256 KiB frame ceiling. The response view is capped at 255 KiB and 196 KiB while pending to leave room for reconciliation and grouping. Larger input remains with the caller. Space, validation, corruption or contention failures never authorize overwriting another recovery entry.

## Evidence

The [core cases](../../crates/formola-core/tests/drafts.rs) check the clock boundary, canonical validation, corruption, scope isolation and refusal to dispatch invalid edits. [SQLite cases](../../crates/formola-store/tests/drafts.rs) cover reopening, later typing, lost replies, matching and mismatched receipts, stale edits, export isolation and linked files. [Process tests](../../apps/cli/tests/drafts.rs) exercise explicit selection and denial through normal request routing. [Chromium](../../apps/web/test/browser.test.ts) covers real reloads, two-tab contention, cancellation, recovery from packed receipt rows, explicit commit and discard. No human-facing interaction or target-hardware latency claim follows from these cases.


## Removing a synthetic sample

Read `workspace.settings` and `workspace.status`, verify the current sample flag and confirm removal of that named workspace at that head. Resolve any pending draft receipts and finish or explicitly discard uncommitted edits. Close active clients before running `formola workspace remove-sample --workspace UUID --json` with only `incarnation` and `head` on stdin. The head is the canonical unsigned decimal string from the confirmed status.

[Native preflight](../../crates/formola-store/src/sample.rs) takes the exclusive installation lease, verifies the current owner, sample flag, identity, head and integrity and refuses shared state, damaged entries or any unsettled draft. Removal is unavailable after conversion to an ordinary workspace. [The registry](../../apps/cli/src/registry.rs) records a private intent, atomically retires the registration and default selection, then unlinks only checked sample content. The installer lock inode remains. A crash can leave a private intent or non-content floor metadata. If interrupted, examine the registry and retry the same confirmed identifiers for cleanup. Opening a workspace never replays deletion. Separate exports and backups are outside this action.
