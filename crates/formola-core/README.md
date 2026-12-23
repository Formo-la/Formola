# Embed Formola’s domain

`formola-core` 0.1.0 implements the [local v2](../../contracts/local/v2/README.md) issue model without OS, clock, entropy, UI, database or network access. Use the tested toolchain pinned at the repository root. This is the first source-level Rust interface. A durable store owns migration, cancellation, transactions and persistence.

## Use the library

[The standalone consumer](examples/embedded.rs) creates an issue, reads by ID, finishes it and rejects a stale edit with only this crate’s public types. Run `cargo run --locked -p formola-core --example embedded`. Supply independently generated v4 UUIDs for real workspaces, operations, records and revision seeds. The deterministic values in the example are test inputs.

1. Create `State` from trusted workspace, person, device and incarnation identifiers. A verified host supplies `Context`, including trusted source, local time and fresh revision seed. Host authentication and narrow grants precede these calls. No caller input can select a source or authenticated identity through a local v2 command.
2. Use `State::read` and `State::decide` with typed issue identifiers, `Query` and `Command`. Use `State::query` and `State::apply` for all domain methods listed in `METHODS`. Hosts negotiate separate setup, job and external effects. Use `Error::kind` in Rust and `Error::code` at the boundary.
3. Serialize writers. A successful pure decision changes only memory. Atomically commit the returned change set with local metadata, projections, receipts and any sync outbox. Use `delta` immediately after one successful command or `snapshot` for replacement and maintenance. Discard an uncommitted working copy on host failure. A lost response is reconciled with the original operation ID in the same incarnation.
4. Keep raw state, rows, binding maps and checkpoints private. Only transmit a checkpoint through a verified encrypted sync host. Only `export_jsonl` and `write_jsonl` construct portable, account-free transfers. Warn before exposing their plaintext, which can include recoverable deletions. Imports fork under independent authority and a new prefix.

## Decision rules

- The current projection, provisional alternatives, explicit resolution, plan forest, Discussion, Trash and cycle rules follow [DATA-01 through DATA-09](../../docs/genesis/storage.md). Reads use the authenticated local person. The grant broker is responsible for projecting the much narrower session response.
- Tags are ordered by canonical UUID bytes. Retries use canonical sorted JSON members, explicit presence and length-prefixed SHA-256 inputs. Provisional equal values share one visible choice while preserving all tags. A live witness concurrent with deletion keeps both choices. An unrelated change cannot consume that deletion.
- `DomainEvent` is data. A host verifies the [SY-02](../../docs/genesis/replication.md) membership position, encryption, watermarks and causal order before `replay`. The reducer checks binding, method scope, author, references, field constraints and writer allocations. A new authenticated cut transfers current records and retained candidates. Local receipts and former history stay behind. Only the owner may retire approved deletion operations with `purge_checkpoint` after the host verifies the grace period, accepted base and outstanding work. Local grace uses trusted elapsed-time evidence supplied to `purge`.
- `Context::github` is for the trusted adapter after repository checks. The reducer retains event identities, rejects dropped merge evidence and suppresses automatic status choices under concurrent manual edits. Only changed fields are revised. The simulated Core card vanishes when the workspace is converted.
- A query scans the current in-memory projection. Ordered text verification examines at most 100 candidates per list request over a larger result. A page may have no hits and a continuation. Use `issue.count` separately and continue with its own `next` until the authorized count is exact. A text count advances by up to 256 candidates. Reusing a count token after a view change returns `cursor_reset`. Mutable-view cursors reset on head changes. History presents up to 100 changes per issue, with separate individual entries in the change feed.

## Bounds and verification

Atomic groups are capped at 64 changed records and 120 KiB of serialized event data, reserving framing space. Each field retains at most 512 tags. Oversized operations fail before mutation. Hosts also enforce their exact authenticated transport and encoded frame limits. The in-memory engine retains operation and change metadata for replay. Memory grows with retained data. Large searches still sort their matching candidate set and full counts can scan the workspace.

Run `cargo test --locked -p formola-core` and `cargo clippy --locked -p formola-core --all-targets -- -D warnings`. [External tests](tests/domain.rs) cover calendar and encoding bounds, role isolation, stale revisions, concurrent deliveries, retained alternatives, key exhaustion, grouped restore, authenticated sender checks and transfer tampering. These probes exercise domain behavior. Storage crash recovery, host grants and cryptographic transport require separate integration suites.

The six direct dependencies are Serde and serde_json for private codecs and local values, sha2 and hex for SHA-256 digests, uuid for canonical UUID parsing and time for checked Gregorian arithmetic. Default UUID generation and system time features are disabled. Build the isolated minimum with `cargo check --locked -p formola-core --no-default-features` and inspect `cargo tree --locked -p formola-core -e normal,build`.

## Measured development probe

On 18 December 2026 a disposable interim W1 source copy used Rust 1.100.1 on shared x86_64 GNU Linux with the dependency cache already populated, a new output tree and one Cargo job. `cargo check --offline --locked --no-default-features --jobs 1 --timings --message-format=json` resolved 26 external packages in the active target graph. The isolated command emitted 34 compiler artifact messages including build scripts. Peak RSS reported for a single child across the four commands was 263,912 KiB. This measurement excludes simultaneous processes.

| Probe | Elapsed seconds | Rebuilt artifacts |
| --- | ---: | ---: |
| Empty output tree | 428.28 | 34 |
| Identical repeat | 0.26 | 0 |
| Private allocation bound change | 4.64 | 1 |
| Added public constant | 5.94 | 1 |

The host was running multiple simultaneous compiler jobs for other components. The cold check exceeded the provisional [reference target](../../docs/genesis/budgets.md). A release budget decision still requires repeated runs on the specified dedicated hardware. The measurements cover a check during development, before the final projections and local host adapters were integrated.

Run `cargo run --locked --release -p formola-core --example corpus -- 100` to reproduce the bounded seed-41 domain workload. The accepted sizes are 100, 10,000 and 100,000. The generator hashes its canonical command inputs and checks the open and search counts before reporting twenty in-memory calls per probe. It excludes SQLite, IPC, rendering and process startup.

## Transfer and lifecycle notes

`State::from_v1` accepts the legacy issue list with optional per-issue `candidates` maps keyed by field and then operation UUID. It translates every open status to todo. Optional `people` map historical actor UUIDs to display names, and retained `history` entries carry the issue, actor, op and status. Historical people remain inactive. Preserve the old file for rollback and older export tools.

For an existing member, reconcile all pending work before `State::adopt`. Hold the verified generation check through replacement, supply an independent revision seed for every cut and replace the complete local image. A successful adoption preserves the incarnation, prior local receipts and history, advances the local sequence and appends a workspace change with `changed` containing `checkpoint`. Refresh all record views when that marker arrives. `State::join` alone is for a new installation or isolated staging.
