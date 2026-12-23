# Incremental encrypted replicas

The starting point is `5000037b096b03ca8a44a9360123a2ec36c1a193`. This revision covers W8, SY-01 through SY-08, DATA-04, DATA-06, PERF-03, PERF-04 and QA-07. Keep real enrollment closed pending [the independent review and platform gates](../genesis/replication.md). The following evidence is synthetic and local.

## What changes on a normal edit

[Earlier storage measurements](replica-storage.md) isolated SQLite. They did not include opening the original encrypted accepted state. The outgoing reservation, acknowledgment, incoming replay, resume and status paths each read or rewrote a complete authenticated JSON projection. Correct local SQL deltas still left cost proportional to the entire encrypted replica.

The [accepted view](../../crates/formola-sync/src/device/accepted.rs) now keeps the local metadata and people with two roots in the authenticated control record. One tree holds issues, comments and retirement witnesses. The second holds original events needed to verify duplicates and source arbitration. A checkpoint omits that private journal. SQLite retains authoritative local receipts, display history and unsent edits. The full accepted history is distinct from those unsent edits.

The [page index](../../crates/formola-sync/src/device/accepted/pages.rs) routes each typed ID by successive four-bit prefixes of its SHA-256 digest. Each branch has at most 16 edges. A leaf splits above 16 rows or 32 KiB of row data, except for a single larger row. SQLite already bounds an individual source record at 4 MiB. The adapter rejects pages above 8 MiB and splits beyond depth 32. These are local safety bounds, separate from the unchanged wire limits.

A missing edge in an authenticated node or a missing entry in an authenticated leaf proves absence. A referenced page that is missing, corrupt, stale, or unreadable stops the operation. Each page has a fresh random key and nonce and uses the same [AWS-LC AES-256-GCM wrapper](../../crates/formola-sync/src/device.rs) as the control record. The associated data is version zero for immutable pages. Versioned controls start at one. A parent encrypts the complete child anchor, including key, nonce and ciphertext digest. The digest also locates the sealed page in SQLite. The protector still holds the root control anchor independently of the database.

This design avoids two failure modes. Independent encrypted rows without authenticated membership could treat a removed record as absent. A flat signed or sealed directory of every row would reintroduce linear work. The radix index changes paths to the root and leaves unrelated subtrees under their existing keys. A complete replacement on enrollment, a global rebase or adoption builds fresh pages. Rotating the recovery recipient does not grant the new recipient any local page keys. The recovery archive, MLS profile, member proof, generation and relay bytes remain independent of this private format.

## Consistency and failure behavior

- The sync lease fences other sync sessions. A [checked read snapshot](../../crates/formola-store/src/sync.rs) pins identity, clean marker and generation while resolving a set of immutable page references. Local writers may continue. The [Rust page reducer](../../crates/formola-core/src/replication/segment.rs) checks dependent rows and replays each operation using the same domain implementation as complete replay.
- A sender persists the ratchet reservation before any append. It verifies the exact queue prefix and previews accepted replay on a transient record before transmission. The cursor and durable acknowledgment advance only after the complete receipt or byte-identical self echo. Drop the preview on cancellation, conflict or uncertain transport. A retry begins at the last durable cursor.
- The receiver authenticates the whole MLS page and candidate dependencies. The [commit](../../crates/formola-store/src/sync.rs) fences concurrent local changes, applies the Rust delta and projection updates and commits the new control version, encrypted pages, removal of superseded pages, outbox prefix and queue count together. A failed page insert rolls back even earlier deletes in the transaction. A queue-count projection covers the whole tail independently of the 64-operation wire window. Integrity verification compares it to the actual queue.
- The [protector](../../crates/formola-sync/src/device.rs) advances before SQLite. Only definite rejection allows restoration of the previous protected anchor. A crash in the intervening window can still require re-pairing. Enrollment rechecks the preview before using a fresh slot and rechecks the head in the commit. Neither preflight nor the page index removes the need for independent durable anti-rollback.
- [Owner transitions](../../crates/formola-sync/src/checkpoint.rs) verify both accepted trees before pausing the remote group. An invitation also validates the complete base. [Adoption](../../crates/formola-sync/src/exchange.rs) requires review of unsent work. After verifying the old reservation, it streams the remainder of the checked queue in order in one snapshot and checks the head again at installation. More than one wire page of pending work can cross a cut.
- The owner's Add preview refuses a nonempty queue. An ordinary writer can still append during the subsequent network round trips. At publication the owner atomically records a [recipient review hold](../../crates/formola-sync/src/device/review.rs) if there is new unsent work, guarded by the local head. A change between observation and commit leaves the exact staged publication for retry. Resume, pause override, a maintenance refresh and member removal cannot clear the hold. Older control readers reject the held format, including on layout three. An explicit owner confirmation names the published generation and reviewed local head. A new edit or generation makes confirmation stale. Confirmation only clears the hold. Transmission is a later operation.
- Status and resume verify the protected control and local identity. They do not scan unrelated pages. `Device::verify_accepted` traverses both trees and validates the full state on demand. SQLite integrity alone cannot authenticate encrypted content. Out-of-band SQL mutations trip a protected dirty marker. Corruption invisible to this marker may first be detected during a dependent read or explicit verification.
- Large dependency closures and loss of a possible final group deletion witness retain complete validation. Under decision 61 an observed tag nobody knows counts as replaced, so a changed calendar or an old observation no longer needs a complete replay. A checkpoint, purge, activation, membership change or recovery may still require a full state. Prepared archives retain exact encrypted frames for interrupted transfers. Archive input is bounded at 32 MiB, 512 frames and 512 KiB per transfer page. Download restarts from the beginning after interruption. No partial archive grants authority.

## Compatibility

[Layout four](../../crates/formola-store/migrations/004.sql) adds the protected ciphertext table and pending count. New workspaces use it. Layout three remains readable and writable in embedded mode. Upgrading requires an exclusive lease and a new verified backup. The schema change preserves the encrypted control and queue. The first protected write after upgrade converts the authenticated old representation in the same transaction as the new root. No automatic schema migration occurs on open. Older readers reject layout four. A portable fork receives neither protected control nor replica pages. Keep the backup private. Discarding an old ciphertext row does not promise physical erasure from backups, WAL or storage media.

## Reproduce

Use Rust 1.100.1 and the pinned dependencies, a disposable private temporary directory and no production credentials. The direct tests use a synthetic loopback operator, two real Rust participants and volatile protectors. Disable development debug symbols to match the diagnostic builds.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=1
cargo build --locked -p formola-store --example store_perf --example replica_perf
cargo build --locked -p formola-self-host
export FORMOLA_SELF_HOST="${CARGO_TARGET_DIR:-target}/debug/formola-self-host"
export PROBE_SEED="${CARGO_TARGET_DIR:-target}/debug/examples/store_perf"
cargo test --locked -p formola-store --lib --test replica
cargo test --locked -p formola-sync --lib -- --include-ignored --test-threads=1
cargo test --locked -p formola-sync --lib catch_up -- --ignored --nocapture
APPEND_128=1 cargo test --locked -p formola-sync --lib catch_up -- --ignored --nocapture
FORMOLA_REPLICA_PROBE=S cargo test --locked -p formola-sync --lib accepted_cost -- --ignored --nocapture
cargo run --locked -p formola-store --example replica_perf -- S
cargo run --locked -p formola-store --example replica_perf -- M
```

The [transport probe](../../crates/formola-sync/src/e2e.rs) uses the original [version 1 seed-41 generator](../../crates/formola-store/examples/store_perf.rs) for PERF-04 S. It verifies the fixture digest `6d295bb306a1d9c40e22c2dbb4f199a32f727c9d9d6a1d222c0a43f68cb3e7a1`. Run replacement and append separately. Measure from reconnect through sender and receiver application, empty outboxes and 200 body comparisons. Verify both full accepted trees, matching heads and local databases afterward. Count encrypted changes separately from framed binary request and reply bodies before HTTP. The nominal ceilings remain 3 seconds and 98,304 encrypted bytes per direction.

The separate single-edit experiment uses 100 or 10,000 creations, one target and 512-byte bodies on the other issues. It times five independent title edits on the same enrolled pair, including protected sender resume, append, receiver pull, durable application and convergence checks. The write counters include staged ciphertext for reservations, acknowledgments and pages. They exclude SQLite indexes, transaction framing and WAL. This diagnostic is distinct from the original three-edit fixture and cannot qualify the original M storage or memory budgets.

The [storage-only probe](../../crates/formola-store/examples/replica_perf.rs) runs an incoming creation against full apply and page replay in separate processes, then checks records, cursor and full store integrity. Its synthetic sealed value excludes encryption, networking and protected state. Compare those modes only with each other.

## Measured results

These runs used Linux 6.18.64 x86-64, development builds with debug symbols disabled, locked offline dependencies, one build job and temporary files on tmpfs. The machine shared a four-core allowance and memory with other active builds. Tests went through full SQLite commits on this filesystem. Neither tmpfs nor a process kill demonstrates power-loss durability. Scheduling and random identities vary. Small-sample p95 below uses nearest rank and coincides with the maximum.

### Full apply and page replay inside SQLite

| Issue count | Method | Apply µs | Child peak KiB |
| ---: | --- | ---: | ---: |
| 100 | Full | 877,318 | 8,460 |
| 100 | Page | 14,250 | 6,752 |
| 10,000 | Full | 131,837,872 | 118,720 |
| 10,000 | Page | 74,754 | 6,828 |

One full and one page process per count, full first. Both modes passed their final integrity checks. The child sampled Linux VmHWM after applying the change, before comprehensive verification. The storage-only binary SHA-256 was `3fc06852ba6072317109e774172180fd4c2a788b805d48f0544d0b46eb6ceaf4`. Do not attribute these ratios to the encrypted exchange.

### Protected single edits

The baseline used the starting revision with only the timing harness added. The candidate used the page implementation and a single checked SQLite snapshot for each tree decision. Each row below covers a fresh pair, from enrollment through five edits. The setup time includes first publication, pairing, owner cut and guest installation. The measured edit window starts after the local edit and includes resuming the owner. The last column is the highest sampled sum of resident memory for the participant process, local server and live child commands during setup and exchange, in KiB. Sampling requested 250 ms intervals and missed shorter peaks. Shared pages may be counted twice.

| 100-issue pair | Setup µs | Median resume µs | Median sender µs | Median receiver µs | Median total µs | Total p95 / max µs | Total sample SD µs | Peak sampled KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Embedded | 13,916,484 | 119,155 | 396,529 | 226,713 | 946,517 | 1,210,688 | 154,477 | 30,396 |
| Paged | 10,922,385 | 15,372 | 155,343 | 193,495 | 406,303 | 857,495 | 205,771 | 29,556 |

Control size is the stored encrypted control after each edit. The old median was 256,372 bytes on the owner and 142,871 on the guest. With pages it was 7,411 and 5,278. Per edit the owner read four pages and wrote four. The guest read two or three and wrote three. Across reservation and acknowledgement the owner staged 33,910 to 34,602 bytes of ciphertext per edit. The guest staged 13,888 to 16,189. The roots reference additional durable pages. A smaller control record does not imply a smaller complete database.

The trial totals in microseconds were 946517, 1210688, 1191582, 939677 and 882829 before and 351252, 491284, 857495, 406303 and 397113 after. An earlier diagnostic with one snapshot per individual page gave medians of 573008 before and 508142 after. That spread makes the timing evidence provisional. The structural result comes from counting changed paths and checking both copies.

The baseline test binary SHA-256 was `b79f2a94d2398490d0d4c001ff10453b752a5a9add721952aa13eb46a0442713`. The candidate was `53677a5fe9b17e6180303e10a998134e552675efb768081858a13d43e449e5c2` and the ordinary local self-host was `b7d27d1de6e3f5a3c4cac882f5ead8c1f36e59c9107ab24546510dfc061e7d22`. The seed program was `8c3050cdf0a3c24b077d85c8f87c499f202779fd942af96b87f66f2ad4d34224`.

### PERF-04 S

Three fresh pairs per mode. Each issue receives one 128-byte replacement, or an append making its full body 640 bytes. Times are cumulative wall microseconds from reconnect, including all verification reads in the final time. Binary body sizes are reported before HTTP.

| Trial | Owner µs | Guest µs | Verified µs | Encrypted each way B | Request / reply B | Sampled peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Replace 1 | 2,641,235 | 5,401,483 | 7,977,582 | 44,893 | 46,444 / 46,847 | 31,984 |
| Replace 2 | 869,399 | 1,904,435 | 3,085,201 | 44,889 | 46,440 / 46,843 | 31,600 |
| Replace 3 | 1,825,399 | 4,284,294 | 6,889,868 | 44,893 | 46,444 / 46,847 | 31,280 |
| Append 1 | 1,741,246 | 4,372,637 | 7,253,498 | 96,204 | 97,755 / 98,158 | 31,600 |
| Append 2 | 2,289,533 | 6,661,843 | 9,329,472 | 96,205 | 97,756 / 98,159 | 31,444 |
| Append 3 | 1,782,293 | 4,626,430 | 7,228,256 | 96,207 | 97,758 / 98,161 | 31,752 |

All six trials converged at generation 2, position 4 with both queues empty. The largest encrypted body left 2,097 bytes of headroom. **The three-second target failed in this development series.** Replacement median was 6,889,868 µs with p95 and maximum 7,977,582 µs and sample standard deviation 2,568,852 µs. Append median was 7,253,498 µs with p95 and maximum 9,329,472 µs and sample standard deviation 1,205,917 µs. The 200 confirmation reads alone consumed 1.18 to 2.88 seconds. Concurrent builds and probes shared the CPU allowance. No attribution to scheduling alone or release-hardware estimate follows from this run.

Two more pairs per mode used the development test binary `e47f0d69ebc26be00dc4f881a7133ceb2995af0cfb741a4dbabc0b11e140ed8f`, linked directly against the locked Cargo artifacts after moving the adoption check ahead of network I/O and before adding the owner hold. The participant process accounted for approximately 1.44 and 1.52 CPU seconds in 4.762 and 4.888 wall seconds for replacement, 2.36 and 1.67 CPU seconds in 6.207 and 4.619 wall seconds for append. The sampler read process user and system CPU counters approximately every 30 ms and matched samples to the measured verification window. Sampling endpoints differed from that window by at most 29 ms. This excludes operator CPU, waiting and scheduling delay. Wall time remains the acceptance metric.

## Regression controls and limits

The [store tests](../../crates/formola-store/src/tests.rs) exercised 26 unit cases. Five [independent replay comparisons](../../crates/formola-store/tests/replica.rs) passed. Checks include stale writes, rejected prefixes, cancellation, a failed second page insert after prefix and page deletion, preservation of the old root and queue on rejection, a populated layout-three upgrade with backup, and refusal to repair deleted protected pages as disposable projections. The synthetic SQLite-only tests use opaque stand-ins.

The [accepted-state test](../../crates/formola-sync/src/device/accepted.rs) checks old representation conversion, small control, untouched branches, a no-op stage, superseded pages, duplicate operation identity, absence of the synthetic canary in ciphertext and refusal to accept stale ciphertext at a current address even with a clean database marker. Its initial direct checkpoint comparison failed on independently minted receiver revisions. The corrected test uses the receiver’s context revision in complete Rust replay and compares the entire resulting checkpoint without ignoring any fields.

The [loopback cases](../../crates/formola-sync/src/e2e.rs) cover a stale enrollment preview with no protected slot write, interrupted reservation and publication, lost acknowledgment, competing reservation, corrupt grouped frames, member removal, recovery recipient rotation, an isolated fork, and a restore during a planned purge. The [codec tests](../../crates/formola-sync/src/stream.rs) still enforce the packed change-body ceiling, exact frame count, order and duplicate protections. Of 33 test entries in the serial development suite with the owner hold, 31 are functional cases and two are workload probes gated by environment variables. Probe evidence above comes from explicit invocations.

An adversarial adopter test initially succeeded despite an edit during the download. Capturing the head only after download allowed the edit to enter a review it had missed. The corrected test starts with 97 queued operations, including 32 with a lost acknowledgment. The racing edit makes 98 and invalidates the first review. A fresh review reconciles the exact 32 and leaves 66. The owner test independently adds edits after preparation and during publication, restarts the device, refuses a stale generation and stale head, and verifies the guest only receives the changes after explicit approval.

This change makes ordinary work depend on touched pages, event dependencies, queue window and control metadata. Metadata still includes the owner’s deletion timestamps, writer allocation, profile, people and current membership. A large trash ledger or a large pending archive can grow the control. The index adds encrypted branch and page overhead. A complete checkpoint, reviewed rebase, ledger reconciliation or recovery can still use substantial memory. No measurements here support constant-space claims, release approval, a browser enrollment path or independent cryptographic assurance.

### Larger encrypted pair and quota boundary

A 10,000-creation same-day enrollment stopped with `Throttled(81471)` on the embedded baseline. The [operator quota](../../services/self-host/src/quota.rs) reserves 1,260 of 1,400 daily checkpoint writes before pausing. The initial large publication left insufficient same-day headroom for a second cut. A caller must respect the retry interval. No overnight or large-group activation promise follows from the S result.

For a separate synthetic two-day experiment, both disposable local operators used exactly one simulated UTC rollover between initial activation and admission. In a temporary copy of [the loopback entry point](../../services/self-host/src/main.rs), set a process-local flag only after the first successful `publish` response from `native::request`. Add 86,400 seconds to the operator's subsequent `now()` readings while the flag is set. The unmodified quota computation, authorizations, protocol, clients and wall timer still run. The temporary binary was `ab5599a9a4f73442cdfc73a43231df34815c57677d064f7a43509247c15b0e2b`. Run the same single-edit probe with `FORMOLA_REPLICA_PROBE=M` in each build.

The compared paged test binary was `0a1c4b1c94c90aca2c473b9da69bdb6e127839da434c0710ca49f85822988b47`, an intermediate development build before the single-snapshot reader, pre-transmission validation and review-fence refinements. This trial tests the authenticated page layout. Its timings cannot establish final-revision performance.

Immediately after the successful admission cut, before the first measured edit, the owner at storage version 6 held 24,951,476 bytes of embedded control or 7,298 bytes of paged control. In the latter case 8,025 referenced ciphertext pages occupied 26,741,661 logical bytes, with a maximum page of 16,577 bytes. The additional sealed index consumes space. SQLite reported 28,565 pages including 9,459 free in the embedded database, versus 26,985 including 3,364 free in the paged one, both at 4,096 bytes per page. These counts include transient allocation history, exclude sidecars and precede compaction. They do not qualify the original M storage budget.

| 10,000-issue pair | Setup µs | Median resume µs | Median sender µs | Median receiver µs | Median total µs | Total p95 / max µs | Total sample SD µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Embedded | 1,052,233,813 | 11,818,994 | 26,592,939 | 11,904,168 | 70,578,658 | 88,232,761 | 12,456,411 |
| Paged | 1,016,398,709 | 17,448 | 275,581 | 166,806 | 522,247 | 1,152,088 | 309,799 |

Both pairs completed all five edits. The embedded totals in µs were 62457377, 56416884, 77153420, 70578658 and 88232761. Paged totals were 1152088, 522247, 469162, 358181 and 617989. Median encrypted controls were 24,953,300 / 13,742,790 bytes on owner / guest with embedded state, and 7,415 / 5,288 with pages. The paged owner read seven or eight pages, wrote eight and staged 41,691 to 46,277 bytes per edit. The guest read four or five, wrote five and staged 22,482 to 24,778.

A separate Linux sampler polled the participant and operator processes roughly every second from partway through setup until exit. Highest observed participant VmHWM was 355,060 KiB embedded and 267,300 KiB paged. The operator figures were 10,188 and 10,392 KiB. Maximum sampled RSS sums were 363,920 and 276,960 KiB respectively. The participant process included both peers and complete checkpoints. These values include setup costs and cannot isolate peak memory during ordinary edits. The trials ran concurrently under contention, and each timing series uses one pair. Evidence for the structural improvement comes from small controls and bounded page access independent of the timing difference.
