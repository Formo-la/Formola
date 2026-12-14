# Local contract v1

Design specification. Examples describe future fixtures. There is no running API. [Storage](storage.md) defines the commit point. [Replication](replication.md) has its own transport and version. A local receipt never doubles as a relay receipt.

| ID | Contract and reason | Evidence before acceptance |
| --- | --- | --- |
| API-01 B | Validate once in the Rust authority. Reuse that result in library, CLI, TUI, desktop and Wasm. New clients need a public contract independent of a vendor. | M run one operation corpus across entry points. H inspect parity and minimal consumer documentation. |
| API-02 D | Version strict request schemas and extensible results with common typed errors. Bound each exchange to protect small clients. | M cross-language decode, compatibility, pagination, malformed frame and slow-reader fixtures. H check version transitions. |
| API-03 B | Authorize each command. Bind writes to intent, revision and operation identity. Stale work must never silently overwrite. | M interleave two writers, retry after lost reply and deny changed scope. H inspect uncertainty and correction. |
| API-04 P | Use local v1 limits and CLI behavior below as the first compatibility target. Change only through reviewed fixtures. | M test exact edges, exit codes, stdout, interruption and external-client interoperability. H check troubleshooting and accessibility. |

## Embed the library

Proposed Rust names. `formola_core` exposes opaque typed IDs, validated `Issue` values, `Command`, `Query`, `Decision`, `DomainError` and pure validation, matching and transition functions. Given current candidates, an authenticated context, generated IDs and a command, return a change set or a typed denial. Inject clock and entropy at the edge. Expose no SQL, process, async runtime or model type.

For durable embedding, `formola_store::Workspace::open` takes an approved local location, expected workspace and open mode. Provide synchronous typed `query`, `execute`, `receipt` and `changes` methods with deadline and cancellation context, owned page or receipt results, and typed errors. Keep each connection on its owning thread. Open separate handles for other threads or processes. Run blocking calls off UI executors. Callers with custom persistence can use the pure API but must implement the same transactional guarantees before claiming workspace compatibility. Never link two independently configured SQLite engines to the same file in one process.

## Connect a client

Use [private child stdio](architecture.md). No always-running HTTP server. The primary automation path is a local CLI. A third-party client can launch the same serving mode as the native shell. A third-party tool running as the user already has OS-level authority. The constrained adapter in [extensions](extensions.md) is a different path.

- Local v1.0 is UTF-8 newline-delimited JSON. One object per LF, final LF mandatory. Reject duplicate keys, invalid UTF-8 or surrogates, embedded raw newlines, unknown request fields, depth over 16, frames over 256 KiB including LF and numbers outside the agreed field types. Reject early and close on framing errors. Diagnostics use redacted stderr. No banners on stdout.
- First frame `hello` includes offered major and maximum minor, expected workspace UUID and required features. Return selected major, lesser compatible minor, supported operations, effective rights, workspace, local store incarnation, limits and current change cursor. Reject an unsupported major or required capability before writes. Handshake binds one workspace and trusted context. Never trust a caller-supplied actor, device, role or path. Use the setup route below.
- One outstanding command per pipe plus a cancellation control frame referencing an active request ID. IDs are unique in a session, 1 to 64 ASCII alphanumerics. No interleaved results. A cancel has no separate result. Receive the original outcome, or reconcile if the pipe breaks. Default local deadline 5,000 ms, positive integer maximum 30,000 ms including queue time. Stop before commit where possible. A limit during commit can yield an unknown outcome.
- Each regular request has `v` (major), `id`, `method`, `params` and optional `timeoutMs`. Results echo `v`, `id` and exactly one of `result` or `error`. A framing error without a trustworthy ID can use null. Ignore new optional response members. Fail closed on unknown semantics, version, status or required fields. New required fields or changed meanings require a new major. Maintain the previous major read/export path for one stable migration release. Never emulate unsupported writes.
- Store JSON Schema 2020-12 files, positive and negative fixtures and semantics in `contracts/local/v1`. Validate the schema dialect, implement explicit UUID and cross-field checks and compare Rust, Swift and Effect adapters to the same fixtures. Schema checks shape. Rust decides validity and permission. A contract owner reviews generated diffs. Do not generate domain logic per language.

## Set up the workspace

Before hello, a trusted shell uses a separate one-shot invocation. `formola workspace create --json` creates one new workspace at an OS-managed location after local user intent, returning its UUID. `formola workspace list --json` lists registered workspaces for this OS profile with the standard page limits. `formola workspace select <uuid> --json` sets the local CLI default. Apps pass their own selection explicitly to hello. The engine alone resolves paths and validates ownership. Desktop launches the same helper for these calls. Do not expose setup to delegated tools. On a lost creation receipt inspect the registry before another create.

## Select the operation

| Method | Parameters and result |
| --- | --- |
| `issue.list` | Optional status, exact label, text, includeDeleted (false), limit and cursor. Return issue summaries with ID, revision, conflict and deletion flags, title, status and labels where unambiguous. Conflicting fields have no guessed winner. Include next cursor or null. |
| `issue.get` | Full issue UUID. Return current fields and observed tags. On conflict expose counts and paged `issue.alternatives` by field with tags, values and authorized provenance. Keep recoverable deletions marked. |
| `issue.create` | Client-generated issue UUID, operation UUID, incarnation and fields. Use keys `issue`, `op`, `incarnation` and `fields` containing at least `title`. Require absent ID, including tombstones. |
| `issue.update` | Same identity fields plus expected revision and nonempty patch. Omitted fields stay unchanged. No null deletion shortcut. Completing and reopening set status explicitly. |
| `issue.delete`, `issue.restore` | Identity and revision. Change life explicitly. A stale edit cannot restore a deletion. |
| `issue.resolve` | Identity, revision, chosen values and complete observed tags for the conflicting fields per SY-02. Reject incomplete or stale choices. |
| `operation.get` | Operation UUID. Return authorized receipt or absent in this incarnation. A still-executing writer may finish later. |
| `issue.history`, `changes.list` | Issue ID for history, otherwise workspace scope. Cursor plus limit. Return local sequence, within-commit ordinal, operation ID, issue ID and changed fields subject to rights. A change cursor resumes strictly after the last returned entry. Refetch on reset. |

In later releases negotiate these capabilities explicitly. `workspace.status` returns current head, open mode, pending count, last verified position and observed sync state per SY-01. `workspace.export` and `sync.run` start one authorized job per session. Return a job ID. Use `job.get` for phase, terminal receipt and paged output and `job.stop` to interrupt. For export, stream base64 chunks of at most 128 KiB decoded, one per reply, with a strictly increasing ordinal and final integrity record. Write only through a user-selected shell destination. A helper never chooses a client file path. Limit transfer jobs to ten minutes per attempt with a 30-second idle timeout. A disconnected export restarts from a new snapshot. Publish no partial file. Sync jobs reconcile durable receipts at restart. Import and backup recovery require a separate trusted maintenance invocation with exclusive access. Do not enable maintenance through the ordinary tool contract.

Read pages default to 50 and allow 1 to 100. Stop before the frame limit, return continuation after the last examined record and never skip a matching row that did not fit. An oversized individual result returns `limit` and a narrower query route where available. Split alternatives and their tags across pages. If a safe resolution would exceed v1 framing, keep the conflict, provide lossless export and require a contract extension. Cap opaque cursors at 512 bytes. Bind to workspace, incarnation, normalized filter, order, scope and local position. Validate rather than trusting cursor contents. Issue pages also bind the view sequence. On any change restart that listing with `cursor_reset`. Changes and history use an append cursor on the pair (sequence, ordinal). Test a one-entry page through two changes to the same issue in one accepted append. On retention loss or incompatible ordering request a fresh snapshot.

## Perform a bounded edit

Synthetic transcript. Start a trusted session with the existing workspace below. Omitted hello and read responses are described in the text. Treat each line as a separate exchange after the previous response. These are proposed JSON fixtures.

```json
{"v":1,"id":"h","method":"hello","params":{"maxMinor":0,"workspace":"634fc58e-4cc0-408f-8daa-705521f2edd7","require":["issue.get","issue.update","operation.get"]}}
{"v":1,"id":"r","method":"issue.get","params":{"issue":"398f7df5-e3a8-4b0c-9e26-b5c54ab35508"}}
```

Assume the response authorizes this operation and gives the incarnation and open issue revision used below. Persist the client operation ID before sending. Check the target and field against the grant.

```json
{"v":1,"id":"w","method":"issue.update","params":{"issue":"398f7df5-e3a8-4b0c-9e26-b5c54ab35508","incarnation":"9fa83579-9d9d-431e-8253-b3ff92cd757e","op":"cacfbb27-ab42-4bfa-9abe-6badaca08a31","expected":"ec4f565a-bcba-407f-a9e4-87e59b3ffb29","patch":{"status":"done"}}}
{"v":1,"id":"w","result":{"op":"cacfbb27-ab42-4bfa-9abe-6badaca08a31","issue":"398f7df5-e3a8-4b0c-9e26-b5c54ab35508","revision":"04aafd7d-4cb5-45c1-b240-c7940ae4ee1b","changed":["status"],"durability":"local"}}
```

Reread with a fresh request ID. Verify status and revision. Report later edits separately. On lost output, inspect `operation.get` with the original op. If needed resend the exact request semantics with the same op and a fresh correlation ID. Never substitute a fresh revision without review. A distinct stale write would yield, for example,

```json
{"v":1,"id":"x","error":{"code":"stale","retryable":false,"outcome":"unchanged","recovery":"reread"}}
```

## Script the CLI

Require an explicitly selected local workspace. `--workspace` accepts its UUID and defaults to the selected one. Fail without a unique selection. `formola capabilities --json` returns the complete hello result including selected protocol, workspace, incarnation, change cursor, operations, limits and effective access. Use this context for issue creation. Recheck incarnation on every new connection. `formola issue list` accepts `--status` (open or done, omitted means both), `--limit` (integer, default 50), `--cursor` (opaque string, default start) and `--text` (string, omitted means all). `formola issue get` requires a full UUID. `--json` is a boolean switch, default human output. Examples are in [language](language.md). For writes and other methods, `formola request --json` reads one regular request from stdin after implicit local selection and negotiation. No issue content is required in process arguments.

Machine mode writes one complete result envelope to stdout on handled success or failure. No prompts, colors or progress. Process termination can leave truncated output. Treat it as unknown for writes. Correlation IDs for shorthand CLI calls are generated. Error objects always carry code, retryable boolean, outcome (`unchanged` or `unknown`) and recovery action. Add a field name or retry delay only when safe.

| Exit | Codes | Caller response |
| --- | --- | --- |
| 0 | result | Verify a consequential change |
| 2 | invalid, limit, unsupported | Correct input or negotiate |
| 3 | absent | Recheck identity within scope |
| 4 | stale, conflict, cursor_reset, op_reused | Read again or review. Never force. |
| 5 | denied, read_only | Respect scope. Hide unauthorized item existence. |
| 6 | busy, timeout, cancelled, unavailable | Reconcile uncertainty first. Retry only if marked safe with bounded backoff. |
| 7 | storage, incompatible, internal | Preserve work. Diagnose or recover before retry. |

Use explicit control cancellation on a pipe or interrupt in CLI. If interrupted gracefully, return the known receipt or cancellation state. A forced signal has OS-specific status. Keep machine grammar independent of language settings.
