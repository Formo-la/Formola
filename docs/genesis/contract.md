# Local contract v2

Design specification. Examples describe future fixtures. There is no running API. [Storage](storage.md) defines the commit point. [Replication](replication.md) has its own transport and version. A local receipt never doubles as a relay receipt.

| ID | Contract and reason | Evidence before acceptance |
| --- | --- | --- |
| API-01 B | Validate once in the Rust authority. Reuse that result in library, CLI, TUI, desktop and Wasm. New clients need a public contract independent of a vendor. | M run one operation corpus across entry points. H inspect parity and minimal consumer documentation. |
| API-02 D | Version strict request schemas and extensible results with common typed errors. Bound each exchange to protect small clients. | M cross-language decode, compatibility, pagination, malformed frame and slow-reader fixtures. H check version transitions. |
| API-03 B | Authorize each command. Bind writes to intent, revision and operation identity. Stale work must never silently overwrite. | M interleave two writers, retry after lost reply and deny changed scope. H inspect uncertainty and correction. |
| API-04 P | Use local v2 limits and CLI behavior below as the first compatibility target. Change only through reviewed fixtures. | M test exact edges, exit codes, stdout, interruption and external-client interoperability. H check troubleshooting and accessibility. |
| API-05 B | Require independent authorization for each external recipient and session. Expose only the broker's narrow method set to a delegated tool. | M try stale, stopped, wrong-target and out-of-grant writes. H trace selection, command, branch, destinations and actual receipts. |
| API-06 D | Return filtered, grouped views with consistent counts and marked provisional values. Keep edits available. | M compare all pages and counters against a full authorized scan, including concurrent candidates. H inspect scope, choices and focus. |

## Embed the library

Proposed Rust names. `formola_core` exposes opaque typed IDs, validated `Issue` values, `Command`, `Query`, `Decision`, `DomainError` and pure validation, matching and transition functions. Given current candidates, an authenticated context, generated IDs and a command, return a change set or a typed denial. Inject clock and entropy at the edge. Expose no SQL, process, async runtime or model type.

For durable embedding, `formola_store::Workspace::open` takes an approved local location, expected workspace and open mode. Provide synchronous typed `query`, `execute`, `receipt` and `changes` methods with deadline and cancellation context, owned page or receipt results, and typed errors. Keep each connection on its owning thread. Open separate handles for other threads or processes. Run blocking calls off UI executors. Callers with custom persistence can use the pure API but must implement the same transactional guarantees before claiming workspace compatibility. Never link two independently configured SQLite engines to the same file in one process.

Publish Rust API compatibility and migration notes by crate version. The library uses the same operation meanings, outcomes and limits as the wire contract. A pure decision alone cannot issue a durable receipt. No stable Rust binary layout is part of local v2. Keep bindings thin under [ARC-06](architecture.md).

## Connect a client

The Public API consists of the library, CLI and [private child stdio](architecture.md) mode. Document the contract openly. Keep ordinary CLI scripting, embedding and first-party IPC available offline. The Public API Power opts a device into third-party client setup and [delegated access](access.md). Enabling it starts no listener. Only the distinct MA-03 foreground action can open a bounded device endpoint. Machine v1 and the MCP bridge have separate negotiation and narrower rights. No hosted issue API, per-device API key or decryption credential is needed. A third party invoking the same executable as the person can already use their OS authority. A preference cannot enforce process isolation. Never offer this unrestricted channel to a delegated tool.

Launch `formola serve --stdio` using a trusted absolute executable. Drain diagnostics separately.

- Local v2.0 is UTF-8 newline-delimited JSON. One object per LF, final LF mandatory. Reject duplicate keys, invalid UTF-8 or surrogates, embedded raw newlines, unknown request fields, depth over 16, frames over 256 KiB including LF and numbers outside the agreed field types. Reject early and close on framing errors. Encode 64-bit counters, sequences, ranks and external numeric IDs as canonical ASCII decimal strings without leading zeroes, plus signs or negative zero. Encode bounded parameters such as limit, cycle and timeoutMs as JSON integers. See [MD2](research/model.md). Diagnostics use redacted stderr. No banners on stdout.
- First frame `hello` includes offered major and maximum minor, expected workspace UUID and required features. Return selected major, lesser compatible minor, supported operations, effective rights, workspace, local store incarnation, limits and current change cursor. Reject an unsupported major or required capability before writes. Handshake binds one workspace and trusted context. Never trust a caller-supplied actor, device, role or path. Use the setup route below.
- One outstanding command per pipe plus a cancellation control frame referencing an active request ID. IDs are unique in a session, 1 to 64 ASCII alphanumerics. No interleaved results. A cancel has no separate result. Receive the original outcome, or reconcile if the pipe breaks. Default local deadline 5,000 ms, positive integer maximum 30,000 ms including queue time. Stop before commit where possible. A limit during commit can yield an unknown outcome.
- Each regular request has `v` (major), `id`, `method`, `params` and optional `timeoutMs`. Results echo `v`, `id` and exactly one of `result` or `error`. A framing error without a trustworthy ID can use null. Ignore new optional response members. Fail closed on unknown semantics, version, status or required fields. New required fields or changed meanings require a new major. For one stable migration release support previous-major read/export of still-v1 sources only. Reject v1 writers and v1 access to v2-only data with `incompatible`. Never collapse six statuses or hide a conflict to simulate compatibility.
- Store JSON Schema 2020-12 files, positive and negative fixtures and semantics in `contracts/local/v2`. Validate the schema dialect, implement explicit UUID and cross-field checks and compare Rust, Swift and Effect adapters to the same fixtures. Schema checks shape. Rust decides validity and permission. A contract owner reviews generated diffs. Do not generate domain logic per language.

Publish a self-contained schema per negotiated version and profile alongside its fixtures. Give it a stable identifier and lowercase SHA-256 of exact released bytes. Add optional `schema` with `id` and `sha256` to local v2 hello results and CLI capabilities. This is additive. A legacy omission permits only a known compatible local version with a separately verified matching schema. Require both fields in machine v1. Check against trusted artifacts before effects. Refuse unknown semantics or a digest mismatch, even on a compatible major. Never download code or schemas at a peer-supplied address. Capabilities describe the current session, each command rechecks actual authority.

## Set up the workspace

Before hello, a trusted shell uses a separate one-shot invocation. `formola workspace create --json` reads one JSON object containing only `name` from stdin, creates one new workspace at an OS-managed location after local user intent and returns its UUID and immutable prefix. The sample option requires a separate interactive choice. `formola workspace list --json` lists registered workspaces for this OS profile with the standard page limits. `formola workspace select <uuid> --json` sets the local CLI default. Apps pass their own selection explicitly to hello. The engine alone resolves paths and validates ownership. Desktop launches the same helper for these calls. Do not expose setup to delegated tools. On a lost creation receipt inspect the registry before another create.

## Select the operation

Use [DATA-02 to DATA-09](storage.md) for validation, defaults, member identity, display and retention. Capabilities are explicit. A build without an optional operation returns `unsupported` before side effects. Request parameters are objects. Read one issue with exactly one of `issue` (UUID) or `key` (complete workspace-scoped human key). Resolve the key to its UUID and current revision first. Mutations require UUIDs. Return both identifiers on authorized issue rows, details, related issue references and receipts.

Every workspace mutation after setup requires `op` and `incarnation`. Callers persist fresh operation UUIDs across retries. Use `expected` for the current local target revision, except creations that check absence. The server supplies principal, device, binding, role, authorization and tags from the trusted context. Results include the post-commit revision, changed field names, operation and local durability, with child results where applicable. On identity, version or scope mismatch refuse before effects. Never treat a consequential job's queued receipt as completion.

### Read a list

[Decision 49](views.md) adds the negotiated [views extension](../../contracts/local/v2/views.json). Use `view.list` to read built-in, personal and shared definitions, permissions and scope revisions. Use `view.put` with a complete definition or explicit null to create, replace or delete against the current scope revision. A definition can carry presentation preferences. Execute a named or inline `query` through `issue.list` or `issue.count` with only `limit` and `cursor` alongside. The active inline query `{}` includes closed issues. Use `"all"` for the open preset.

API-06. Without `query`, `issue.list` accepts these optional parameters. Combine constraints by intersection. Use the same predicate for summaries, totals and badges where authorized.

| Parameters | Accepted values and defaults |
| --- | --- |
| status, showDone | `open` (default) or exactly one of `backlog`, `todo`, `progress`, `review`, `done`, `canceled`. The boolean showDone defaults false and can add Done to open only. Reject incompatible combinations. |
| priority, assignee, cycle | One of `urgent`, `high`, `medium`, `low`, `none`. A person UUID, `me` or null for unassigned. A positive cycle number or null for unplanned. Omission leaves each filter unrestricted. |
| label, text, view | Exact label and bounded search string. Both default absent. View defaults `active`. In `trash` omit the implicit status constraint and show recoverable deletions with their restore state. |
| groupBy, sortBy | Group by `status` (default) or `none`. Sort within groups by `latestChange` descending (default) or `key` ascending by ASCII prefix then numeric value. Break ties by ascending issue UUID. |
| limit, cursor | Integer 1 to 100, default 50. Omit cursor for first page. |

Return `items`, `viewSequence`, `counts` and `next` (opaque cursor or null). Each item includes issue, key, revision, title, status, priority, assignee, due, cycle, labels, parent, life, conflict field names and authorized PR summary if present. A search that matched an alternative identifies its field. Apply the selected group order across page boundaries. Status groups follow DATA-02. The wire list stays flat. A page break inside a group creates no new group or count.

Counts are exact for the full authorized filtered view at that sequence, independent of page size. Return `total`, `open` and `byStatus` with all six entries including zero, or `counts: null` until verified. Priority-grouped views also include `byPriority` with all five entries, after exclusions and before pagination. Open sums the first four statuses. Never sum overlapping pages. For a filtered scan, a separate bounded `issue.count` accepts the same constraints and a continuation. Bind partial sums to the same immutable view in engine state or recompute. Do not accept client-supplied totals. Return null counts and `next` while incomplete. A changed sequence invalidates both count and item cursors.

### Read and change records

| Method | Parameters and result |
| --- | --- |
| `issue.get` | UUID or key. Return the summary plus body, rank, placement, plan counts, Discussion reference, change sequence and observed digest per field. Return provisional values, conflict indicators and alternate counts. |
| `issue.alternatives` | UUID or key, field, revision and page. Return candidates with tags, values and permitted provenance, including which is displayed. Split large tag sets across pages. Stale version resets the read. |
| `issue.create` | Fresh `issue` UUID, `fields` with required title. Defaults empty body and labels, todo, priority none, assignee, due, cycle, parent and rank null. Accept validated overrides. Rust allocates the human key in the transaction. Reject an existing or retired ID. |
| `issue.update`, `issue.resolve` | `issue`, expected and nonempty `patch`. Omitted fields stay unchanged. Clear only nullable fields with null. Use plan.move for placement, dedicated methods for system fields and never update the key. Resolve through the target fields' observed context below. Reject `open` as a stored status. |
| `plan.list`, `plan.move` | Issue summaries with an attached parent also supply `parentKey`, including when the parent is outside the selection. Older helpers can omit it. List direct child summaries by parent UUID or key in plan order with exact done and total when known. Each current row adds `plan` with that item’s own direct `done` and `total` at the same sequence, including zeros. Counts apply before paging and exclude detached and non-live edges. Only status `done` contributes to done. Older v2 rows can omit this object. Treat absence as unknown. Move names the child UUID and revision, destination parent and rank (both null to detach) and expected view sequence. For insertion from selected text supply the source revision and selected UTF-8 byte range at creation. |
| `issue.deletePreview`, `issue.delete`, `issue.restore` | Preview by UUID or key and requested action, page through scope, return a view-bound scope digest for root, affected descendants and attached discussions. Submit `issue`, expected, that digest and view sequence after review. Reject a changed scope, retired record or oversized atomic group. Restore never undoes an external post. |
| `comment.create`, `comment.list` | Create names the issue UUID, expected issue revision, fresh comment UUID, body, optional replyTo and mentions. Append with server-bound author. List by issue UUID or key with paging, reply links, reactions, actor, source kind and revision. |
| `comment.alternatives`, `person.alternatives` | Record UUID, field, revision and page. Use the same authorized candidate response as `issue.alternatives`. Include revision and per-field observed digest in comment and people rows. |
| `comment.update`, `comment.delete`, `comment.restore`, `comment.react` | Issue UUID, comment UUID, expected comment revision and current issue revision. The author may replace body with mentions, delete or restore while retained. Any authorized person may set their own boolean `plusOne`. Reject modifications to an unavailable parent issue. |
| `people.list`, `person.update` | Page over person IDs, display names, avatar references, active state and current self. Each row names the palette `color` its avatar draws, and the page lists the `avatars` a person can choose. Show initials without a color for an unknown reference. Update only one's own profile by UUID and expected revision. Device binding uses [verified pairing](replication.md). |
| `workspace.settings`, `workspace.update` | Read authorized settings with revision and scope. Update only owner-controlled editable fields with expected revision. Use dedicated admission and policy flows for roster, allocator and publication changes. Never return device secrets or arbitrary paths. |
| `operation.get` | Operation UUID. Return authorized receipt or absent in this incarnation. A still-executing writer may finish later. |
| `issue.history`, `changes.list` | Issue UUID or key for history, otherwise workspace scope. Cursor plus limit. Return stable sequence, ordinal, op, target and changed fields under current rights. The change stream keeps individual writes. The displayed history may group typing. |

For a delete or restore preview use the DATA-03 fingerprint encoding over action, workspace, incarnation, principal, view sequence, root ID and the complete sorted sequence of (entity kind, UUID, revision) in scope. Recompute under the write lock. Include comment and reaction changes in issue revision checks. Require explicit review of disputed life values before any destructive resolution.

For equal concurrent values retain all their tags. For a disputed ordinary field display the candidate with the greatest operation UUID interpreted as 16 unsigned bytes in network order. This rule says nothing about time. Follow [SY-02](replication.md) for life, placement and GitHub observations and [EXT-03](extensions.md) for manual status precedence. Let the person inspect a different candidate without writing. An unrelated field remains writable. Editing or choosing a disputed field is a resolution of that field only. For issues, placements, comments and profiles, both update and resolve require the current revision and an `observed` map for each target in dispute. A value is the lower-case SHA-256 hex digest of all that field's distinct observed UUIDs concatenated as raw bytes in ascending order. Return the digest at read time, including for paged alternatives. Recompute under the revision check and record the actual tags. Missing context yields `conflict`, changed context yields `stale`. Never infer consent to resolve a deletion from ordinary typing.

Dispatch a multi-selection as independent operations with distinct IDs and expected revisions. A single Undo action submits separate inverses for confirmed successes against their post-write revisions. Preserve separate failed, unknown and successful outcomes, including a second race during Undo. Reconcile unknowns before retry. The atomic scope inside one plan deletion is distinct from this multi-selection.

## Run a bounded job

`workspace.status` returns head, open mode, pending count, last verified position and observed sync state per SY-01. `sync.pending` pages the authorized pending changes. `workspace.export` and `sync.run` start one authorized transfer per session. Return a job ID. Use `job.get` for phase, terminal receipt and paged output and `job.stop` to interrupt. For export stream base64 chunks of at most 128 KiB decoded, one per reply, with increasing ordinal and final integrity record. Write only through a user-selected shell destination. Limit transfers to ten minutes per attempt with a 30-second idle timeout. Restart an interrupted export from a new snapshot. Publish no partial file. Sync jobs reconcile durable receipts before resuming. Import and backup recovery require a separate trusted maintenance invocation with exclusive access.

API-05. Negotiate powers separately. Keep trusted control, delegated session and local assistant channels distinct under [EXT-01 through EXT-03](extensions.md).

| Caller and methods | Inputs, limits and observable result |
| --- | --- |
| Trusted client, `github.startWork`, `github.refresh`, `github.pullRequests` | Start uses issue, expected, reviewed branch/base and valid local grant. Return job ID, then separate ref and conditional local receipts. Refresh runs one bounded authorized observation. Read links by issue with paging. Offline reads expose last observation only. |
| Trusted client, `session.start`, `session.get`, `session.stop` | Bind issue, expected, selection or whole issue, allowed fields and operations, chosen command, branch, destination and deadline to a locally approved grant. Start returns an opaque device-local session ID. Read phase, log page and verified effects by ID. Stop revokes broker access and starts termination. Recheck process exit and external outcomes. |
| Session pipe, `session.read`, `session.progress`, `session.draftPr`, `session.review`, `session.propose` | Return only approved selection and plan fields. Progress appends one attributed comment. A draft PR uses the approved GitHub adapter, issue, branch and fields. Review can set only `review`. Propose records a suggested edit without applying it. Require distinct op IDs and current revisions for writes. No arbitrary commands, general CLI proxy, merges or silent grant expansion. |
| Local assistant, `formola assistant --stdio` | Expose only `issue.read` and `issue.propose` after approval for a selection. Map to restricted reads and per-edit proposals. The person separately approves any write against its original revision. |

The broker supplies the bound identity and incarnation on the confined channel. End a grant on stop, revocation, expiration or session loss, with an absolute 30-minute maximum for EXT-02. EXT-01 assistant channels and [machine v1](access.md) have a tighter 15-minute ceiling. The trusted broker maps delegated operation and creation references to fresh host-generated IDs under the MA-02 replay rule. A regular command deadline limits a single call. It never extends the session. A tool's OS and network rights can exceed its broker permissions. Keep GitHub and session state outside domain records except approved link, issue and Discussion changes. Verify actual branch, PR, local receipt or process outcome separately. Never infer delivery from an exit code.

## Resume a page

All reads use the list page bounds. Stop before the frame limit. Continue after the last examined record and never skip a matching row that did not fit. An oversized individual result yields `limit` with a narrower route where available. Cap opaque cursors at 512 bytes. Bind to workspace, incarnation, normalized filter, order, authorization scope and local position. Validate cursor contents and recheck rights. Issue and mutable view pages bind the view sequence. On change return `cursor_reset`. Change cursors resume strictly after the returned (sequence, ordinal) pair, even when two entries share a commit. On retention loss or incompatible order request a fresh snapshot.

## Perform a bounded edit

Synthetic transcript. Start a trusted session with the existing workspace below. Omitted hello and read responses are described in the text. Treat each line as a separate exchange after the previous response. These are proposed JSON fixtures.

```json
{"v":2,"id":"h","method":"hello","params":{"maxMinor":0,"workspace":"634fc58e-4cc0-408f-8daa-705521f2edd7","require":["issue.get","issue.update","operation.get"]}}
{"v":2,"id":"r","method":"issue.get","params":{"key":"COR-128"}}
```

Use the [Core fixture](fixtures.md) in a disposable test workspace. Assume the authorized response maps COR-128 to the UUID below, with status `progress`, priority `urgent`, an open PR #482 and the shown revision after a manual status override. A person now chooses Done. Persist the client operation ID before sending. Check the target and field against the grant.

```json
{"v":2,"id":"w","method":"issue.update","params":{"issue":"398f7df5-e3a8-4b0c-9e26-b5c54ab35508","incarnation":"9fa83579-9d9d-431e-8253-b3ff92cd757e","op":"cacfbb27-ab42-4bfa-9abe-6badaca08a31","expected":"ec4f565a-bcba-407f-a9e4-87e59b3ffb29","patch":{"status":"done"}}}
{"v":2,"id":"w","result":{"op":"cacfbb27-ab42-4bfa-9abe-6badaca08a31","issue":"398f7df5-e3a8-4b0c-9e26-b5c54ab35508","key":"COR-128","revision":"04aafd7d-4cb5-45c1-b240-c7940ae4ee1b","changed":["status"],"durability":"local"}}
```

Reread with a fresh request ID. Verify status and revision. Report later edits separately. On lost output, inspect `operation.get` with the original op. If needed resend the exact request semantics with the same op and a fresh correlation ID. Never substitute a fresh revision without review. A distinct stale write would yield, for example,

```json
{"v":2,"id":"x","error":{"code":"stale","retryable":false,"outcome":"unchanged","recovery":"reread"}}
```

## Script the CLI

Require an explicitly selected local workspace. `--workspace` accepts its UUID and defaults to the selected one. Fail without a unique selection. `formola capabilities --json` returns the complete hello result including selected protocol, workspace, incarnation, change cursor, operations, limits and effective access. Use this context for creation. Recheck incarnation on every connection.

- `formola issue list` maps `--status` (six stored values or open), `--show-done`, `--priority`, `--assignee` (UUID, me or none), `--cycle` (number or none), `--label`, `--text`, `--view`, `--group-by`, `--sort-by`, `--limit` and `--cursor` to API-06. Use its defaults. For assignee and cycle only, none maps to null.
- `formola issue get` requires a full UUID or key. `--json` is a boolean switch, default human output. [CLI examples](language.md) start with seven open and one Done in Core. The above update leaves six open and two Done if nothing else changed.
- For writes and other methods, `formola request --json` reads one regular request from stdin after implicit local selection and negotiation. Avoid sensitive text in process arguments.

Machine mode writes one complete result envelope to stdout on handled success or failure. No prompts, colors or progress. Process termination can leave truncated output. Treat it as unknown for writes. Correlation IDs for shorthand CLI calls are generated. Error objects always carry code, retryable boolean, outcome (`unchanged` or `unknown`) and recovery action. Add a field name or retry delay only when safe.

| Exit | Codes | Caller response |
| --- | --- | --- |
| 0 | result | Verify a consequential change |
| 2 | invalid, limit, unsupported | Correct input or negotiate |
| 3 | absent | Recheck identity within scope |
| 4 | stale, conflict, cursor_reset, op_reused | Read again or review. Never force. |
| 5 | denied, read_only | Respect scope. Hide unauthorized item existence. |
| 6 | busy, timeout, cancelled, unavailable | Reconcile uncertainty first. Retry only if marked safe with bounded backoff. |
| 7 | storage, incompatible, internal, key_exhausted | Preserve work. Recover safely. For exhaustion see DATA-06. |

Use explicit control cancellation on a pipe or interrupt in CLI. If interrupted gracefully, return the known receipt or cancellation state. A forced signal has OS-specific status. Keep machine grammar independent of language settings.
