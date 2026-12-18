# Native workspace storage

This crate owns W2's SQLite transactions, live-file admission, recovery and portable transfer adapter. The [shared row codec](../formola-core/src/rows.rs) keeps import, export and materialization semantics available in the browser without a SQLite dependency. The [domain](../formola-core) owns validation, allocation, authorization, fingerprints, event reduction, history and query semantics. The host registers approved paths and owns the operating system profile. Read [storage policy](../../docs/genesis/storage.md), [local v2](../../docs/genesis/contract.md) and [machine v1](../../docs/genesis/access.md) together.

## Use the trusted entry point

Open a separate `Workspace` handle on each writer thread. Supply an approved private path and the expected workspace UUID from a trusted registry. A path or role provided over an untrusted channel is never sufficient. `create` and `sample` create separate files. The sample requires explicit user intent. Run the crate's executable documentation for a minimal offline consumer.

`capabilities` returns supported domain methods, the bound person and device, incarnation, rights and cursor. `call` accepts the method and JSON parameter object. Persist a new UUIDv4 operation ID and incarnation before submitting a write. Use the issue UUID and last acknowledged revision on updates. Preserve a stale draft. Fetch the latest value and alternatives and obtain a new decision before replacing it.

`execute` performs a conditional write. `query`, `changes` and `receipt` are read paths. The cancellation function is a bounded, nonblocking flag or deadline check with no database reentry or I/O. The writer checks it before acquisition, after taking the immediate transaction and after staging the final effect. A successful result follows the SQLite commit and continuity update. On `Error::unknown()`, reopen and reconcile the same operation. A missing receipt alone cannot prove a racing writer has stopped. A storage error is sanitized. Never copy a SQLite diagnostic, command body or local path to a peer.

`delegate` is restricted to a verified, supervised broker. It accepts only review and short progress, generates independent internal operation and comment IDs, stores compact peer receipts and charges at most one review and three comments per grant. The debit, original fingerprint, ID mapping, receipt and effect commit together. The broker owns grant issuance, subject authentication, session expiry, revocation, Stop and final output authorization. Its cancellation check must reflect those controls. The trusted controller alone may inspect `delegation_log` after closure. The timestamp is the acceptance clock recorded inside the transaction. Samples, independent forks and enrolled workspaces are ineligible under this conservative local path.

`sync_lease` serializes a sync session separately from ordinary writes. `sync_apply` snapshots, runs the authorized pure apply closure outside the write transaction, and conditionally commits the new validated state, sealed control record and exact acknowledged outbox prefix together. A racing writer invalidates the entire attempt. `sync_ack` advances an authenticated sender cursor and removes exactly its acknowledged queue prefix with no incoming decisions. `sync_cas` advances only the sealed control record on an existing enrollment. `sync_outbox` returns up to 64 entries in acceptance order and `sync_pending` gives the full count. The sync adapter authenticates data, protects secrets, checks membership and supplies anti-rollback evidence. A database copy cannot establish that evidence.

## Operate and recover

- Use a private per-user directory on a supported local disk. Unix checks reject group or world writable parent directories, database links and public database files. Linux checks an allowlist of local mount types. Common synced directory names are rejected. The host must approve the location and effective permissions independently. Mount labels alone cannot prove local behavior, exclusivity, encryption or durability.
- Keep the database, SQLite journals, `.floor`, `.lease` and any `.sync` lock together. SQLite opens without URI interpretation or symlink following. Each writer verifies WAL, foreign keys and synchronous FULL with 250 ms busy timeout. The immediate transaction verifies the workspace, installation, schema, principal and generation. The supported schema is generated from [001](migrations/001.sql), [002](migrations/002.sql) and [003](migrations/003.sql). Reader or writer mismatch fails closed.
- Store typed deltas and immutable local receipts in checked rows. Issue, label and count indexes are disposable projections. Ordinary queries use the shared domain projection. Read metadata, candidates, checked rows and projections in one WAL snapshot for each request. No hydrated cache crosses requests. Recheck identity and generation inside the immediate writer transaction. Out-of-band SQL edits set a persistent dirty marker. Explicit verification checks untouched content, projections and SQLite structure across the whole database. Schedule it before backup, migration and recovery, and on suspicion of damage. Opening by itself only checks the envelope and touched rows. `checkpoint` requests PASSIVE and returns busy, total and checkpointed WAL pages. No idle poller runs.
- The installation binds the canonical path and Unix inode. A separate 40-byte generation floor binds that identity, workspace and incarnation. The writer synchronizes the new floor after the SQLite commit before reporting success. An interruption can leave a newer database. A successful checked open advances its floor. A reader samples that floor before its first SQLite snapshot read, so a commit racing the pinned snapshot cannot retroactively revoke a valid read. Missing, torn or mismatched markers and older snapshots fail closed. These checks detect ordinary copy and rollback mistakes. A complete device rewind or malicious same-user replacement is outside their guarantees.
- `verify` compares schema, SQLite integrity, foreign keys, authoritative row checksums, counters, typed state, all issue and label indexes and counts. On a verification failure, close all handles and preserve the original with its sidecars. Work on a protected copy. `rebuild_projections` regenerates derived tables only from valid authority in one checked transaction. Never repair a corrupt source of truth by guessing. Checksums detect accidental damage and do not authenticate a sender.
- `upgrade` needs the exclusive maintenance lease and a new backup destination. It verifies an online backup before transactional schema generation 1 or 2 to 3 migration. On failure the older coherent database remains available. The independent `migrate_v1` path transforms legacy JSON data in UUID order without modifying the input. A missing history or device grant cannot be reconstructed from a legacy export. No automatic shared-lineage migration is attempted.
- `maintenance` reports database and WAL sizes, pending operations, retained history gaps, conflict counts, imported policy count and retention state. Values are advisory across racing calls. `retention_review_on_open` tells the host to check its time evidence. `purge` requires independently established elapsed time and refuses an enrolled workspace. Defer if wall time is uncertain. A fresh native import starts a new grace period. Retention is logical. Prior exports, backups, journals, file-system snapshots and copies can survive it.
- `backup` uses the SQLite online backup API in bounded steps with a 30-second copy deadline. It verifies the staged copy and flushes before no-clobber publication. `restore` and `fork` recover only portable records into a new local workspace. Reconcile before changing the registry. Keep the original backup. A backup can contain local plaintext, sealed state and protected records.

## Transfer format

`export` streams a consistent plaintext snapshot to a same-directory temporary file, verifies a complete re-import and publishes without overwriting. `import` validates the selected file, stages a new database, checks its projections and publishes only a verified generation. The [synthetic Core fixture](fixtures/core-v2.jsonl) is generated from four fixed UUIDv4 inputs by the `synthetic_fixture_matches_native_and_exercises_grouped_trash` test. The test checks byte identity. All actual workspace identities are freshly randomized.

Use UTF-8 JSON Lines with one compact object per LF-terminated line. Keys use sorted ordering and the pinned serde_json encoding. Reject duplicate keys, noncanonical lines, unsupported versions, trailing bytes, invalid tags and inconsistent references. Header keys are `format`, `schema`, `workspace`, `head` and `historyStart`. The schema is 2. Each subsequent record contains `kind`, `id` and `value`, ordered by workspace, person, issue, comment, retired marker and history. Sort IDs within kinds. History uses zero-padded 20-digit positions and retains sequence and ordinal in the value. Placement, repository observations, alternatives, replies and reactions remain attached to their authoritative entity records. The final object includes counts per emitted kind and a lowercase SHA-256 over all preceding bytes including LF.

Preserve original human keys and record IDs. A fresh 12-uppercase-hex-digit suffix on the three-letter base creates a new namespace for future keys. Reset the writer allocation to one, rotate revisions and create a new workspace, person, device and incarnation. Historical contributors remain inactive. Retain former publication policies as inert values for explicit review. Disable effective publication. Never transfer local receipts, device authority, credentials, grant budgets, ratchets or an outbox. The file still contains private content, history and Trash. User-authored text can itself contain secrets.

The portable boundary is 256 KiB per line including LF and 128 MiB total. Generation 3 permits two million rows and 1 GiB of persisted authoritative payloads with a 4 MiB individual row limit. This does not change the smaller PERF-04 total disk targets. Explicit full-state operations including joining, export and sync still have a 256 MiB materialization guard. Use the paged APIs for large local data. Sealed sync state has a separate 128 MiB cap. A larger transaction must fail atomically. Import and validation currently materialize the bounded file and typed state in memory. Reserve space for sidecars, staging, indexes, verification and retained originals. A disk-full error leaves the original transaction uncommitted. An I/O error at commit or final publication requires reconciliation. SQLite FULL depends on the OS and storage stack.

## Reproduce

Run from the repository root with the pinned Rust toolchain.

```sh
cargo test --locked -p formola-store
cargo clippy --locked -p formola-store --all-targets -- -D warnings
cargo run --locked --release -p formola-store --example store_perf -- S
cargo run --locked --release -p formola-store --example store_perf -- M
```

The [probe](examples/store_perf.rs) accepts S, M or L. Only use L as an isolated capacity probe with adequate disk and memory. Record verification separately from ordinary read costs. To measure subsequent launch costs on persistent synthetic data, append the path and expected workspace UUID of an explicitly disposable empty local database. Otherwise a temporary database is removed on exit. The fixture uses seed 41, 64-byte ASCII titles, 512-byte bodies, 20 labels, three durable writes per issue, every fifth issue complete and one search hit per hundred issues. SHA-256 covers the deterministic issue ID, creation fields and two patches encoded as one JSON array plus LF per issue, excluding random workspace identity and resulting revisions.

The JSON report gives fill duration, per-operation medians, nearest-rank p95, maxima, process high water where Linux exposes it, database and sidecar bytes after a passive checkpoint, sampled WAL growth, one same-process reopen and integrity verification. It omits ten warm-up writes per class and ten warm-up reads before 200 measured reads per class. The process high water is sampled before final verification. Read results and final counts are checked. A same-process reopen is not a cold launch. A noisy shared Linux run cannot ratify [reference hardware budgets](../../docs/genesis/budgets.md).

The suite uses real temporary SQLite files, a child exiting before and after commit, two writers racing one revision, a saturated SQLite page budget, interrupted schema expansion, projection and record corruption, stale outbox acknowledgment, grant replay and debit exhaustion, portable tampering, grouped deletion, restore and retirement. The page budget exercises SQLite's full-database path. It cannot model a failed disk controller or total power loss. See the [layout and maintenance review](../../docs/qualification/storage.md) for the segmented read and write paths, repair after a failed open, marker compatibility, scoped retirement and the remaining cost of full-state transfer, delegation and replicated apply.

### Development observations

The initial disposable two-connection SQLite probe ran on shared Linux 6.18.64 x86_64, Intel Xeon Platinum 8573C, Rust 1.100.1, two Cargo jobs. Its initial dependency resolution and fetch took 10.748 s. A fresh dev compile reported 2 min 17 s. SQLite 3.55.0 kept the competing reader on its previous snapshot and returned `DatabaseBusy` after 275 ms with a 250 ms busy timeout. Rollback let the other connection take the write. Scheduling can extend that timeout.

On the first native implementation, a debug S run on the same shared host took 8,442 ms to fill. Database bytes were 1,974,272, sidecar bytes 4,255,800 and process high water 11,052 KiB. This exposed excessive overflow-page usage for long composite-key records. The authoritative payload table was changed to a rowid table while preserving the unique typed key. The later installation floor adds an independent synchronization point after commit. These implementation changes prevent attributing any subsequent speed difference to a single factor. The S input digest is `6d295bb306a1d9c40e22c2dbb4f199a32f727c9d9d6a1d222c0a43f68cb3e7a1`. Treat these shared-host observations as engineering diagnostics only.

A subsequent debug run with the rowid payload table and generation floor reproduced the S digest. It used 1,040,384 database bytes, 4,227,000 sidecar bytes, a sampled WAL maximum of 4,194,192 bytes and 10,152 KiB process high water. All 489 pending WAL pages checkpointed. Fill took 17,450 ms, reopen 1,809 ms and full verification 716 ms. Shared CPU contention and debug code make the timing unsuitable for product approval. The smaller on-disk payload is the reason to retain this table layout for further measurement.

| Operation | Samples | Median µs | p95 µs | Maximum µs |
| --- | ---: | ---: | ---: | ---: |
| Create | 90 | 38,877 | 139,110 | 287,916 |
| Edit | 90 | 41,735 | 137,060 | 218,107 |
| Complete or relabel | 90 | 43,691 | 207,265 | 390,776 |
| Get | 200 | 680 | 38,533 | 94,229 |
| History | 200 | 808 | 58,583 | 177,855 |
| Filter | 200 | 15,248 | 72,761 | 173,321 |
| Search | 200 | 10,227 | 48,841 | 87,373 |

The isolated Linux normal-dependency graph had 44 distinct package/version entries including this crate. The graph contained one SQLite binding and no networking or TLS stack. Check `cargo tree --locked -p formola-store -e normal` again in the integrated workspace. A separate required test starts eight native handles, races 24 successful writes and checks every receipt and final count. That bounded functional trace does not measure sustained 15-minute stress.

## Retain an editor draft

The trusted host opens a [DraftJournal](src/draft.rs) at an approved private
path for its editor, issue and incarnation. Save the `Draft` after changes
and before sending a prepared operation. Reopen the same journal on restart.
It restores the original pending operation and base revision, restarts the
pause clock and leaves input-method composition pending. Look up the same
operation receipt and keep a stale draft for review. The journal never
submits an operation. Keep the journal path separate from the database,
exports and backups. Explicit discard requires a readable scoped checkpoint.
