# Embedding and conditional local actions

Baseline `22c7b4dca5f06ec33927ee6e51dad22b2f7350b9` uses the core of `6ef54945563507f6fa312b31ec4f9ca4d33f319e`. This exercise covers ARC-01, DATA-04, DATA-07, C-06, G-07 and [PERF-01 to PERF-03](../genesis/budgets.md). It uses synthetic local data only. See the [existing measurements](performance.md) for installed client boundaries.

## Choose the working set

* A trusted local store can pass its checked dependency set to [Segment](../../crates/formola-core/src/embedding.rs). Use `read_issue` and consume the projection once with `decide`. Supply the true history length from the same generation. Store the delta and derived indexes atomically before returning a durable result. The caller owns locking, authorization, integrity, completeness and rollback. For SQLite use the [existing transaction planner](../../crates/formola-store/src/pages.rs). An arbitrary subset can omit reservations, older operations or plan edges. Never accept untrusted rows on this path.
* The [typed test](../../crates/formola-core/tests/domain.rs) compares a status change with the full decision in a 20-issue fixture without parents or competing values. One metadata row, one person, the target and its creation event suffice there. Both the receipt and all delta bytes including the history offset agree. This fixture cannot prescribe four rows for an arbitrary change.
* Use [State::visit_rows and State::hydrate_rows](../../crates/formola-core/src/rows.rs) when a complete local state is required. They stream the encoded side one row at a time. The caller must verify generation completeness separately, discard partial staging on any sink error and surface missing rows as errors. Compatibility methods still collect or accept a vector. A full state retains all issues, bodies, versions, receipts, history and replay data. Its memory grows with that data.
* Nested field witnesses usually have a single operation. [Sorted entries](../../crates/formola-core/src/flat.rs) avoid a separate tree node per field and retain lexicographic operation order. The same layout stores sparse event changes and receipt fields. History now stores typed columns and projects only the requested rows. Neither mechanism truncates conflict alternatives or acknowledged requests. The SHA-256 of a synthetic two-write serialized state, concatenated row kinds, IDs and bytes in snapshot order, then portable export is `afd3b36bda30b0bb82c3b34ea5a7650c5544968b4730e3579f86f05a6b304caa` against both the original release library and the compact implementation. The fixture also checks malformed legacy status, unknown fields and interrupted streams.
* [In-memory reads](../../crates/formola-core/src/read.rs) formerly filtered and selected over the whole issue map for every cursor. Each handle now remembers one ordered view for up to 100,000 issues. Each entry stores a packed UUID and a lazy 64-bit negative filter. Every request checks authorization, filter shape and the full cursor, including search text. The order is reused across search terms only at the same head and non-text parameters. Possible hits still go through the core matcher. Skips count toward candidate offsets. The index is omitted from clones, serialization and equality. A cold filter still scans and sorts, a write changes the head, and larger sets use partial selection. A separate count continuation memo retains a single verified prefix.

## Reproduce the diagnostics

Use the [public corpus](../../crates/formola-core/examples/corpus.rs) with Rust 1.100.1 on Linux. Use a fresh process for each run and record user plus system seconds and high-water KiB using `wait4`. This shared x86-64 host had a four-CPU quota and simultaneous compilation. Latency varies widely. Each probe takes 20 samples with no exclusions. Median and p95 are sorted entries 10 and 19. Setup includes 30,000 provisional decisions for M. The M input SHA-256 under seed 41 is `17c4d676b8cd59c22915534e9e001bdc66ede17af1fb22fe1628a8227c029a3f`. The single-window probes do not establish time to a result.

```sh
cargo test --locked -p formola-core -p formola-web
cargo clippy --locked -p formola-core -p formola-web --all-targets -- -D warnings
cargo build --locked --release -p formola-core --example embedded --example corpus
cargo run --locked --release -p formola-core --example embedded
cargo run --locked --release -p formola-core --example corpus -- 10000 journeys
```

The table records consecutive full-process M runs before adding complete journeys. Get, filter, history, rare, common and miss are p95 microseconds. Unfavorable runs remain visible. Repeated windows and filters can reuse work. Compact storage reduced retained memory while selection still repeated on every call. The ordered implementation in the isolated core tree `176f0c92a504deeb045172763ed64d22b35cd3f2` improved median filter time to 208 and 368 µs, versus 68,814 and 221,916 µs in the two baseline runs.

| Run | KiB | CPU s | Wall s | Get | Filter | History | Rare | Common | Miss |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline | 291044 | 11.110 | 13.805 | 1091 | 91504 | 55278 | 68684 | 85194 | 143709 |
| Compact only | 187136 | 7.640 | 21.271 | 55 | 141161 | 64037 | 138823 | 327221 | 314875 |
| Ordered | 187160 | 2.782 | 9.217 | 22 | 21447 | 28685 | 2556 | 32143 | 78 |
| Baseline | 291044 | 12.718 | 57.728 | 29 | 493512 | 363454 | 583374 | 552202 | 601253 |
| Ordered | 187120 | 5.722 | 30.717 | 29 | 120724 | 61642 | 7274 | 32474 | 2445 |

The baseline, compact-only and ordered corpus executables respectively hashed to `c72e33cd0f1d2f563860567f6bd7aaa2dae5c231a3eb23d39dd61042f3d4593a`, `3150cdbbf41c3292da48b4cfdc6b0865bc30c2566234b5e7cc91a7baa6aff118` and `0c60c82098247ea11d94aaff42b0f3bd771a6177c2103b76b2374ef541888bb0`. An initial build failed on the missing double-ended keys iterator and was corrected before measurement.


## Complete search journeys

The separate `journeys` mode advances through the first 50 matches or verified exhaustion. The ordered build took 90 calls for the first 50 distant results, one for common and 80 to exhaust a miss on M. Revisiting the text of thousands of rows dominated repeated journeys. The lazy term filter in the isolated core tree `43ed1348c23180c9aa9502ba00506b7badc28521` retained the same counts and cursor positions. Every series starts after the ordinary probes. A first traversal can sort a new view and populate thousands of negative filters. The next traversals reuse that view until it changes.

The final examples were linked with `rustc` 1.100.1 edition 2024, optimization level 3 and symbols stripped, using locked release dependencies and an optimized standalone build of the same core source. Both the [consumer](../../crates/formola-core/examples/embedded.rs) and empty host ran. The stripped sizes were 1,035,512 and 332,416 bytes, adding 703,096 bytes for this subset. The final corpus executable SHA-256 was `2d18f4432761c8753c2c1255fd2eef83baae194fc7f337912533d5b34afb47cf`. S checked one distant hit, 50 common hits and exhaustion at one call each.

| M series | Peak KiB | CPU s | Wall s | Get p95 ms | Filter p95 ms | History p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| With masks 1 | 187456 | 4.480 | 15.096 | 0.021 | 18.513 | 14.401 |
| With masks 2 | 187496 | 7.779 | 25.909 | 0.284 | 33.069 | 27.829 |

| Series | Search | First ms | Median ms | p95 ms | Max ms |
| --- | --- | ---: | ---: | ---: | ---: |
| M ordered | distant | 283.760 | 378.411 | 714.832 | 878.252 |
| M ordered | common | 181.819 | 0.466 | 17.139 | 181.819 |
| M ordered | miss | 380.129 | 404.676 | 640.910 | 770.487 |
| M masks 1 | distant | 1024.964 | 1.854 | 44.658 | 1024.964 |
| M masks 1 | common | 94.477 | 0.219 | 16.201 | 94.477 |
| M masks 1 | miss | 238.336 | 0.487 | 18.871 | 238.336 |
| M masks 2 | distant | 439.821 | 7.683 | 28.674 | 439.821 |
| M masks 2 | common | 99.106 | 0.388 | 23.226 | 99.106 |
| M masks 2 | miss | 213.505 | 2.425 | 27.344 | 213.505 |

Peak memory including setup fell about 35.6% against the baseline, even with the longer probe. The cold first traversals still exceed 100 ms for distant results and misses. Filter and history p95 exceeded 20 and 25 ms on the second run. The 100 ms search target applies through results or exhaustion. These observations on a shared host cannot qualify the reference system or confirm a cold-start budget.

<details>
<summary>Observed journey durations in microseconds, in execution order</summary>

```text
M ordered distant [283760, 215704, 251787, 236872, 277314, 714832, 426025, 540602, 520447, 878252, 433777, 265442, 267889, 346460, 397285, 424297, 378411, 303281, 431622, 488914]
M ordered common [181819, 659, 6505, 466, 431, 318, 317, 4502, 1602, 413, 1329, 8679, 390, 372, 1465, 393, 335, 17139, 1877, 452]
M ordered miss [380129, 495661, 285006, 319384, 317681, 314364, 542072, 412650, 375497, 640910, 596062, 480114, 622548, 605747, 403761, 770487, 404676, 465254, 373832, 385584]
S masks distant [208, 2370, 19, 11, 9, 10, 10, 10, 9, 10, 8, 9, 8, 8, 8, 8, 41, 10, 8, 8]
S masks common [21527, 4445, 37162, 1142, 337, 4463, 408, 335, 340, 301, 319, 21725, 1529, 779, 467, 21994, 3578, 39668, 563, 315]
S masks miss [31, 4, 3, 3, 3, 3, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3]
M masks 1 distant [1024964, 29292, 740, 2485, 15815, 13392, 11902, 936, 1854, 5334, 771, 718, 697, 44658, 752, 704, 15602, 762, 741, 14402]
M masks 1 common [94477, 337, 214, 12711, 423, 247, 774, 276, 201, 200, 200, 196, 219, 198, 16201, 218, 235, 229, 201, 199]
M masks 1 miss [238336, 669, 487, 427, 449, 15201, 597, 452, 430, 18871, 521, 444, 10708, 579, 466, 428, 462, 426, 16863, 553]
M masks 2 distant [439821, 12250, 7683, 11155, 28674, 1236, 2193, 9117, 8361, 1179, 10660, 7801, 1708, 6759, 8380, 1653, 11296, 1277, 2460, 1132]
M masks 2 common [99106, 600, 348, 365, 23226, 362, 323, 1018, 388, 1454, 834, 10083, 594, 343, 377, 5385, 370, 376, 330, 2118]
M masks 2 miss [213505, 9821, 5499, 7725, 797, 2425, 6223, 1193, 7279, 27344, 770, 6442, 747, 717, 689, 17000, 1804, 841, 715, 7891]
```

</details>

## Local actions

[State::prepare_undo](../../crates/formola-core/src/undo.rs) takes a trusted person context and a closed object with `incarnation` and 1 to 100 `items`. Each item contains `issue`, `original` (the applied operation ID) and `op` (a fresh UUID). The issue IDs and all operation IDs must each be unique. Retain separate results of the original submission. A missing local receipt is unknown, even when the original caller has already seen an error. Reconcile uncertain outcomes before retrying.

A returned item carries either `error` or an ordinary `command` with `method` and `params`. Apply only the prepared commands through the normal writer and track each actual result separately. Revision checks remain in force if another edit arrives after preparation. A property reversal reads earlier observed values from retained events. Missing preimages after an import, checkpoint or purge require review. A resolved conflict with distinct predecessors cannot be automatically undone. Trash inverses recheck the exact changed issues, subordinate revisions and discussion sequence. Reprepare each remaining group after a committed head change. External side effects are outside this local operation.

The [Wasm bridge](../../crates/formola-web/src/bridge.rs) uses strict duplicate-key checking for the Undo request bytes. `Engine.copy_preview` takes the reviewed ID, revision and decimal head. Omit the history limit for Markdown or pass an integer from 1 through 100 for the explicit AI projection. The JSON fields are `text`, `provisional` and `historyTruncated`. Use these methods only with a verified view containing every required row. Review free text for sensitive material before any transfer. These methods do not submit writes or access a clipboard, a model or a network.


### Dependency checks on the trusted host

The [native implementation](../../crates/formola-store/src/pages.rs) now prepares Undo inside one checked read transaction. It verifies file identity, continuity, generation, consistency and the local binding before selecting rows. It verifies checksums on every fetched record. The Rust planner validates the request, deduplicates lookups and returns each inverse through the original reducer checks. No command runs in this transaction.

1. From the local header, call `Segment::undo_targets`. Include all people, the target issues and any ancestor chains. Look up receipts and events for the original operations and proposed inverse operations. Keep missing operations distinct from a failed database read.
2. For each original event, call `StorageRow::undo_dependencies` on the verified logical event row. Split packed operations first. Load the returned event IDs even when several changed fields share a predecessor. The scope, when present, specifies the inverse deletion or restoration. Supply the same dependency set as the corresponding preview, including every candidate descendant or deletion group member and all attached discussions.
3. Deduplicate addresses and supply a single checked generation to `Segment::prepare_undo`. Its result has the same shape as the complete-state call. The ordinary writer checks the current generation again at submission. Native planning caps selected rows at 2,000,000 and encoded data at 256 MiB before constructing the selected segment. Large discussions and recovery groups can still be expensive. The selected read does not perform whole-database maintenance verification.
4. For `Segment::copy_preview` use metadata, the issue, its direct children and the ancestor chains used for `issue.get`. Include the newest matching history rows in chronological order through one more than the requested AI limit. At the maximum this means retaining 101 positions to detect truncation. Plain Markdown needs no history.

A two-field Undo with 16 unrelated issues read six logical rows. They were metadata, the person, the target, its original receipt and event, and one predecessor event. No history was loaded. The [workflow](../../crates/formola-store/tests/workflow.rs) compares paged preparation with the full state on a batch containing a property change, a deletion group and a missing operation. It checks that an intervening child edit blocks the inverse of a restoration.

## Verification scope

Formatting, pin checks and all-target Clippy with warnings denied passed for the affected crates. The locked native run passed one map test, 40 domain tests, five browser adapter tests and doctests. A separate test executable linked against the optimized standalone library also passed all 40 domain tests. Cases include a missing original receipt, stale sibling, race between preparation and submission, exact retry, invalid authority, duplicate request keys, preview truncation and sparse Unicode offsets. The browser adapter tests run on Linux. The separate Wasm compilation here was stopped to avoid duplicating the integrated build. Use the joined host evidence for browser delivery and execution. No interface, clipboard or deployment was exercised in this probe.

The subsequent paged Undo change passed 71 tests across core, domain, store and workflow using `cargo test --locked -p formola-core -p formola-store --lib --test domain --test workflow`. Clippy with warnings denied covered those crates and their tests. This check exercises Rust and SQLite. Browser directory selection and transaction completion require separate host tests.
