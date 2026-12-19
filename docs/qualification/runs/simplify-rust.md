# Shared transfer, replica adoption and SQLite boundaries

Private Linux diagnostics against `af33b6b7de923be8a8c6e313f5ac2ca1070dbd2e`. This extends [embedding](../embedding-closure.md) for CORE-01, DATA-04, DATA-09 and [PERF-01–04](../../genesis/budgets.md). Conditions were Rust 1.100.1, x86-64, locked release builds, synthetic seed 41, four shared CPUs and competing builds. The machine cannot qualify reference-device latency.

## What changed

- **Transfer.** [One decoder](../../../crates/formola-core/src/rows/transfer.rs) owns canonical bytes, order, reservations, identities, rebind and digest. Direct import consumes typed rows and validates the complete graph at EOF. Staged hosts still audit before installation. The prior direct path accepted the source workspace as the fresh person, device or incarnation. The new [regression](../../../crates/formola-core/tests/domain.rs) failed there, then both paths refused those aliases. Both limits and clock boundaries remain. A transport error following the trailer still aborts the fork.
- **Replica.** [Join](../../../crates/formola-core/src/replication.rs) can consume an authenticated JSON tree after roster checks. The borrowed API and serialized checkpoint stay unchanged so interrupted cuts can resume. Adoption validates the old history and receipts against the replacement before moving them. Missing historical targets and conflicting retries leave the old graph intact. The rejected alternative of serializing the projection directly would change JSON key order. A scratch check incorrectly required pre-join revisions to survive rebinding. Comparing owned and borrowed joins at the same fresh incarnation passed.
- **Local operations.** [Metadata](../../../crates/formola-core/src/rows.rs) borrows the actual settings, bindings and policy history on each delta. Local and rebound shared headers match the original byte digest. The [native read counter](../../../crates/formola-store/src/pages.rs) went from two checked rows to one for status, settings, count and empty list, with damaged metadata still rejected. Reads no longer request a revision or wall clock. The native row checksum compares borrowed SQLite bytes to a fixed array. Mediated writes retain the consistency check in the verified header.
- **Lock lifetime.** One parallel run returned `busy` during an isolated damage-repair check that passed alone. No descriptor trace established that run's cause. A [Unix reproducer](../../../crates/formola-store/src/tests.rs) kept a duplicate file description over workspace close and deterministically returned `busy` before the change. [A guard](../../../crates/formola-store/src/database.rs) explicitly unlocks retained workspace, draft and maintenance leases. The regression requires exclusion while active, immediate reacquisition after drop and continued exclusion after closing the inherited duplicate. No retry or timeout was added.

## Matched probes

### In-memory M

The [corpus](../../../crates/formola-core/examples/corpus.rs) creates 10,000 issues with 30,000 operations. A single baseline / shared-reader pair took 782,512 / 593,466 µs to import 26,876,786 bytes, and 597,168 / 374,947 µs to adopt the same cut after joining. These first comparisons used the new harness against core alone on the baseline and core built with store on the candidate. They are workload diagnostics, with different host feature sets and variable scheduling.

On the same final core/store binary, Linux process peak was 339,308 KiB for borrowed join and 302,144 KiB for owned join. One borrowed / owned run measured join including JSON disposal at 1,005,729 / 171,433 µs, then adoption at 1,805,112 / 269,701 µs. These are single observations. A separate low-priority baseline / candidate adoption pair took 9,064,191 / 21,690,690 µs before the repeat series was stopped for integrated verification. No latency speedup is established. Both APIs still require a complete checkpoint. Keep live durable work on scoped reads.

The complete-state journey used 182,316 KiB peak. Over 20 observations each, distant hit, common hit and miss took 90, 1 and 80 calls. Their p95 / maximum values were 20,900 / 138,324, 3,591 / 37,048 and 23,814 / 86,711 µs respectively. Initial distant search exceeded 100 ms. The history p95 / maximum was 17 / 36,460 µs.

The release suite passed 107 tests including the store doctest. The damage, lease, process-loss and read-counter tests also passed together three times. The stripped typed example grew from 1,049,304 to 1,054,040 bytes. Its 721,624 bytes above a 332,416-byte empty Rust executable fit the incremental 1 MiB limit. The public [stored](../../../crates/formola-store/examples/stored.rs) S consumer completed cancellation, exact replay, export, recovery and 64 reopen cycles. Descriptors returned from four to four. Read/write p95 were 1,257/29,543 µs with maxima 26,321/131,710 µs.

### Native M

A [storage probe](../../../crates/formola-store/examples/store_perf.rs) ran baseline then changed on separate tmpfs fixtures with unchanged SQLite durability settings. Both hashed to `6d7987f17f011b28fa6ff7e06b9511c0dc1f75fca4f9a477cd4abf41413cd7fe`. The database plus measured sidecars used 101,134,744 bytes in each run. Temporary memory storage cannot prove physical persistence or power-loss behavior.

| Microseconds except peak | Baseline | Changed | Additional changed run |
| --- | ---: | ---: | ---: |
| Create / edit / complete-or-relabel p95 | 2001 / 1840 / 1906 | 3806 / 3643 / 3663 | 10089 / 9749 / 10092 |
| Get / history p95 | 142 / 1291 | 93 / 2214 | 817 / 206 |
| Filter median / p95 / maximum | 13482 / 45882 / 132807 | 4592 / 29018 / 77656 | 4070 / 22388 / 32458 |
| Search p95 / 81-page distant hit / 40-page count | 12424 / 132643 / 53944 | 6034 / 69983 / 14240 | 2332 / 24071 / 17857 |
| Process VmHWM KiB before integrity pass | 7552 | 7568 | 7796 |

Filtered p95 still exceeded 20 ms. Across three additional opens of the last fixture, the same public 50-row label filter gave wall p95 of 37,513 / 40,570 / 32,007 µs. The corresponding scheduled-time p95 values from the first `/proc/self/schedstat` counter were 10,526 / 12,214 / 8,815 µs. Each arm discarded ten warmups and timed 200 calls. The counters are approximate and wall time governs. Bundled SQLite selected `issue_status` plus covering `label_value` for the candidate walk. Forcing primary-key lookup required a separate sort and gave inconsistent CPU results. There is no basis here for a second index or for claiming the wall gate. The additional run's largest completion/relabel was 361,034 µs.

## Reproduction

```sh
cargo test --release --locked -p formola-core -p formola-store
cargo clippy --release --locked --all-targets -p formola-core -p formola-store -- -D warnings
cargo build --release --locked -p formola-core --example corpus --example embedded -p formola-store --example store_perf --example stored
e=${CARGO_TARGET_DIR:-target}/release/examples
"$e/embedded"
for mode in adopt adopt-owned import journeys; do "$e/corpus" 10000 "$mode"; done
"$e/corpus" 10000 archive | sha256sum
TMPDIR=/dev/shm "$e/store_perf" M
"$e/stored" S
```

To reproduce against an unchanged baseline library, copy only the candidate `corpus.rs` example into a disposable baseline checkout. Replace the unavailable `State::join_owned(checkpoint,` in the unused arm with `State::join(&checkpoint,`, build core alone for that probe and omit `adopt-owned`. This fixture originally reused issue 8 as the target incarnation and correctly failed. Its independent IDs now lie above all generated records. Preserve failed raw outcomes and never reuse a real workspace.
