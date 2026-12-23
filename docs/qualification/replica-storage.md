# Receiver storage and accepted replicas

The [original qualification](sync.md) measured the encrypted exchange on S after the sender stopped rebuilding SQLite for acknowledgements. This follow-up starts at `22c7b4dca5f06ec33927ee6e51dad22b2f7350b9`. It covers W8, SY-01 through SY-08, DATA-06, PERF-03, PERF-04 and QA-07 for synthetic, private local workspaces.

## Why receipt was expensive

One authenticated incoming page advanced two distinct views. The accepted view excludes unsent work and lets the owner make a checkpoint. The local view includes unsent edits. The receiver decoded both in full. It rebuilt the entire records table, issue indexes and totals even for one incoming change. The sealed view also carried a second history and receipt journal. Sender status, reservation and acknowledgement paid the cost of decoding those records too.

The [core page reducer](../../crates/formola-core/src/replication/segment.rs) now reads the same dependency set from either view. Local metadata and people establish authority. Target IDs include the issue, comment and retirement namespaces for creation. Reply chains and placement ancestors supply validation references. Candidate events identify the original status source. A consumed field tag requires evidence from the exact producer or a validated observation of that entity and field. Both views still call the [same authenticated Rust replay](../../crates/formola-core/src/replication.rs). They do not assume that a valid ciphertext authorizes arbitrary changes.

The reducer validates the input closure, replays the entire page in order and validates the resulting closure. Each dirty entity has one final row. History keeps every subordinate change, offset from the last local record. A repeated identical operation leaves the original history and revision intact. Missing historical evidence, global cycle settings and dependency closures over 4,096 lookups or 32 MiB fall back to full validation and replay. These thresholds select the algorithm. They do not relax existing input or storage limits.

The [SQLite transaction](../../crates/formola-store/src/sync.rs) checks file identity, generation, clean marker, sealed version, row checksums and ordered outbox prefix. It stages the page before taking the writer lock, repeats the checks needed to fence a competing writer and commits the delta, indexes, generation, sealed record and acknowledgement together. A failed later event cannot publish earlier changes. Incoming operations never re-enter the sender queue.

## Private control compatibility

The [accepted projection](../../crates/formola-sync/src/device/accepted.rs) keeps the authenticated event log for duplicate detection and source arbitration. Only SQLite needs local receipts, imported policies and display history. The original owner checkpoint still excludes local identity and events. Tests compare that projection with the original complete-state filtering rule. A guest installs its verified joined state directly. Checkpoint adoption and purge fencing now read the checked head without decoding another workspace.

The private control record still uses a JSON State byte string inside the original sealed envelope. Canonical JSON rows have escaped string newlines. A fixed whitespace layout allows the reader to separate the already authenticated rows and decode only the dependencies. Earlier readers accept the resulting State. A compact legacy record goes through complete typed validation before conversion. This layout is private to authenticated local storage. Never use it as an input parser for requests, checkpoints, imports or relay data. Those paths keep their own validation. The installation anchor, ciphertext digest, key rotation, membership checks, public contracts and relay profiles are unchanged.

Only an owner tracks Trash time. Surviving deletion tags retain their first observed time, dated by the later of two clocks. If a page loses a deletion witness, recheck all active tags because one group operation may still cover another item. A checkpoint cannot infer eligibility from a partial view.

## Evidence and scope

[Page equivalence and failure tests](../../crates/formola-store/tests/replica.rs) compare the complete stored result against full replay. They cover duplicates, typed issue and reply changes, a competing local edit that consumed a seed, local receipt preservation, incompatible identities, operation reuse and stale or partially invalid acknowledgement prefixes. A separate control counts lookup keys and inspects exactly which history and entity rows are emitted.

In a detached worktree, the five targeted controls passed in both development and optimized builds. The fifth checks that a concurrent manual status still wins over a GitHub status while keeping the observation. The 24 pre-existing store unit tests also passed in the initial optimized run. Formatting passed across the workspace. Clippy passed for all targets in `formola-core` and `formola-store` with warnings denied. `python3 tools/check.py` passed the pinned governance, vector, negative and lane checks.

All 29 tests in the locked, unoptimized sync build passed serially, including the three normally ignored local relay cases. The [loopback controls](../../crates/formola-sync/src/e2e.rs) cover receipt interruption, paired replication, owner cuts, a racing restore and rollback protection. The [stream controls](../../crates/formola-sync/src/stream.rs) still enforce the encrypted delta budget and atomic group transition. This run used the linked test executable with `--include-ignored --test-threads=1 --nocapture` and a freshly built debug self-host. Their SHA-256 digests were respectively `28811b89237bac1cc8be77fc1773c27104250e229ac021bd9c1790672aa6a5e6` and `b7d27d1de6e3f5a3c4cac882f5ead8c1f36e59c9107ab24546510dfc061e7d22`.

The 100-issue accepted projection test exercises escaped line breaks, Unicode, legacy conversion, reread, truncation and invalid identity. The original local JSON was 287,144 bytes. The reusable accepted projection was 200,384 bytes with the same checkpoint and original event evidence. These byte counts precede control framing and encryption.

The [storage probe](../../crates/formola-store/examples/replica_perf.rs) creates a disposable pair of identical databases. Each has one local creation, a 512-byte body, one receipt, one history item and one event per issue. It times one incoming creation against the existing full `sync_apply` path and the new `sync_replay` path. A fresh process per path excludes generator high water. Linux VmHWM covers startup, open and apply. The clock covers the apply call through commit. The child then checks the head, record version, outbox and full store integrity. The sealed value is a synthetic constant, so these measurements isolate SQLite and Rust replay. S and M refer only to issue counts here. They do not replace the three-edit seed-41 fixture or the encrypted transfer test.

```sh
cargo test --locked -p formola-store --test replica
cargo run --locked --release -p formola-store --example replica_perf -- S
cargo run --locked --release -p formola-store --example replica_perf -- M
cargo build --locked -p formola-self-host
FORMOLA_SELF_HOST="${CARGO_TARGET_DIR:-target}/debug/formola-self-host" cargo test --locked -p formola-sync -- --include-ignored --test-threads=1 --nocapture
```

## Measurements

The probe used source `8aa925f2f0a5ce698399c4b4c1dd31e2556a713f`, Rust 1.100.1 on x86-64 Linux 6.18.64, one build job and locked offline dependencies. The optimized executable SHA-256 was `7d866f274b6ef05b035c282c4c882a7586d8b6ad51d9d23e4dd34710ef3ff9e6`. The machine shared four CPU equivalents and disk with other builds. Both modes ran the same binary. Within each pair the full path ran first. New random identities were generated for each pair.

| Issues | Path | Runs | Median apply µs | Median child VmHWM KiB |
| ---: | --- | ---: | ---: | ---: |
| 100 | Full | 5 | 204,074 | 7,956 |
| 100 | Page | 5 | 41,214 | 5,196 |
| 10,000 | Full | 1 | 27,043,178 | 241,068 |
| 10,000 | Page | 1 | 55,628 | 5,272 |

The five S samples in run order were as follows. The first number in each pair is microseconds, the second is KiB.

| Trial | Full | Page |
| ---: | ---: | ---: |
| 1 | 204074 / 8048 | 62774 / 5200 |
| 2 | 154779 / 8044 | 22177 / 5196 |
| 3 | 213447 / 7948 | 52822 / 5112 |
| 4 | 488932 / 7956 | 12064 / 5124 |
| 5 | 186385 / 7940 | 41214 / 5224 |

All twelve children passed the post-commit checks. The single M pair and wide spread at S are diagnostic. Scheduling, disk contention and order effects prevent treating these as latency guarantees or percentile estimates. The bounded lookup test and absence of unrelated writes explain why M memory fell without depending on a timing threshold.

## Remaining limits

The encrypted accepted view still occupies one durable blob. Reading, authenticating and resealing the bytes remains proportional to its size. Enrollment, checkpoint installation, old-record conversion and uncommon fallback work can still materialize a full view. No result here establishes bounded peak memory for a complete M or L encrypted session. Changing the persistence layout further requires preserving atomic rollback resistance across control data, accepted rows and recipient state. The original archive, frame, resource and timing budgets remain in force. This work does not open real enrollment.
