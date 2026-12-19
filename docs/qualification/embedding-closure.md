# Offline embedding, draft recovery and portable storage

This revision extends the [earlier embedding study](embedding.md) from `5000037b096b03ca8a44a9360123a2ec36c1a193`. It covers ARC-01, CORE-01, DATA-04, DATA-07, DATA-09, C-06, API-06 and the original [PERF-01 through PERF-04 budgets](../genesis/budgets.md). All data in the probes is synthetic.

## Selecting a working set

* For an application that already owns durable storage, [State](../../crates/formola-core/src/lib.rs) supports provisional decisions and full in-memory queries. It retains all conflict candidates, original events, operation receipts, documents and history. A clone or a new hydration drops derived indexes. The trusted host still owns snapshot completeness, local identity and atomic publication.
* [Segment](../../crates/formola-core/src/embedding.rs) accepts checked dependencies from one authoritative generation. A typed read now needs metadata and the target issue. `State::read` and `Segment::read_issue` project the same record fields used for local v2. This avoids materializing and serializing a discussion, body, placement, child summary and conflict metadata just to obtain a title and status. Check `Issue::provisional`, `live` and `deleted`. A disputed deletion can make both life flags true. Inspect alternatives through local v2 before resolving. The full v2 detail, reviewed copy and mutation paths still need their respective closures, including plans, revisions, reservations and operation witnesses.
* For a durable in-process client use [Workspace](../../crates/formola-store/src/pages.rs) with one handle per thread. `read_issue` checks the installation and reads the addressed issue in one SQLite snapshot. `execute_command` uses the ordinary transactional writer. Preserve the exact command, operation UUID and incarnation across a lost reply. Reconcile using `receipt` or retry the same command. A missing receipt while a writer may still be active leaves the outcome unknown.
* The [independent consumer](../../crates/formola-store/examples/stored.rs) uses the public Rust crates, a private temporary directory and local SQLite. It has no service, network, sync or graphical runtime requirement. It exercises successful writes, rejected stale revisions, cancellation, exact retries, portable transfers, restoration and final cleanup.

The full-state engine previously filtered the complete history, newest first, for every issue history or copy request. A rarely edited issue could make each page scan years of unrelated operations. A lazy per-handle index now records absolute positions by packed issue UUID and extends on append. It contains no titles or body copies. Building it takes one history pass. Its size grows with the number of retained operations. Indexed reads seek backwards from an exclusive position. A window with at most 101 entries needs no secondary index. Operation changes, observed tags and changed-field lists have fixed lengths once accepted. Boxed slices remove spare vector capacity from these immutable values, including the common single-tag case. The ordered maps and externally visible JSON stay unchanged. Adoption discards both memoized queries and history positions when it replaces an incoming timeline with the merged history.

## A durable pending submission

1. Persist input and call `edit_draft` with `submit`. An absent pending command after a trigger means there is nothing to send. First input checks its base under the same writer reservation used through durable checkpoint replacement.
2. Keep the issue, returned generation and pending operation ID. [Workspace::commit_pending](../../crates/formola-store/src/draft.rs) checks both addresses under the private lease. It submits only the stored command. Cancellation or an authority error leaves the intent pending. A successful result carries the committed local receipt and an independent `recovery` result. A failed acknowledgment leaves the authority result intact.
3. After interruption, read the current checkpoint. A pending operation can be resumed under the current generation, including after new input. The writer verifies the original fingerprint on a replay. If the private acknowledgment already succeeded, use the receipt directly. Submit a fresh operation only for a new intent. Explicit rejection requires a known uncommitted outcome.
4. [Conditional Undo](../../crates/formola-core/src/undo.rs) now also binds the original writer device, issue key, committed sequence, changed fields and surviving event values to the exact operation. Reversing a deletion or restoration checks the entire affected issue set. A mismatched postimage, absent preimage or conflicting predecessor requires review. The ordinary conditional writer checks intervening changes again.

Private group review previously materialized the whole workspace, including unrelated event bodies, and could hit the native 256 MiB full-state limit. The shared [review reducer](../../crates/formola-core/src/draft.rs) now consumes an exclusive reverse cursor and point event lookups. Full state borrows entries. SQLite seeks the existing `issue_history` index by issue and absolute position, verifying each checksum. A chronological gap cannot become adjacency merely because rows for another issue were filtered out. The reviewer follows original-device operations and direct predecessor tags, checks issue keys, event shapes and surviving values, and rewinds on missing witnesses. A missing witness exposes the raw changes. A failed database read aborts review. It collects at most 100 displayed entries plus a truncation check. A very long group still requires checking each constituent operation. Its complete text history is never buffered.

## Portable files

[Workspace::export and import](../../crates/formola-store/src/transfer.rs) retain the 128 MiB file limit. `export_archive` and `import_archive` opt into the 1 GiB profile using the same canonical v2 lines and trailer. Every line, including LF, remains bounded to 256 KiB before allocation. A file may fit the transfer budget and still exceed the local record or byte quota. Neither profile includes private drafts, operation receipts, grants, sync state or sender credentials. Both contain sensitive plaintext, including Trash.

Exports audit one read snapshot, retain sparse key reservations for shared issuers, emit canonical rows in primary-key order, then reread and validate the private temporary file. Cancellable variants check through audit rows, writes, verification and after syncing the temporary file, immediately before publication. Individual SQLite statements and file sync calls can still block between checks. Imports apply the [shared codec](../../crates/formola-core/src/rows/transfer.rs) under a fresh identity into an unpublished same-directory database. A complete integrity, reference, history and index audit precedes no-clobber installation. The audit retains identities and graph references proportional to workspace size. Full file contents, document bodies and history payloads do not have to coexist in memory.

## Regression coverage

* [Domain tests](../../crates/formola-core/tests/domain.rs) compare scoped and complete decisions, original wire bytes, alternative and deletion projections, append and hydration behavior, and substituted event devices, sequences and field values.
* [Draft tests](../../crates/formola-store/tests/drafts.rs) exercise a 105-edit group spanning a nominal raw page, omitted and failed witnesses, invalid cursor progress, interrupted acknowledgments, stale generations, concurrent input and cancellation. A store test checks the actual SQLite query plan for a seek with no scan or temporary sort.
* [Workflow tests](../../crates/formola-store/tests/workflow.rs) check separate handles, typed cancellation, operation reuse, byte-for-byte agreement with the original transfer, interrupted exports including final publication, corrupt and oversized input, fresh binding and receipt isolation.

An adoption regression warmed the incoming history index across 102 operations before merging. Before invalidating the incoming cache, a retained local change disappeared from the query. The fixed test compares the warm result with an uncached clone and requires the retained operation. A second negative control substituted the final title in a grouped event under its real ID. The group was incorrectly displayed. After checking the surviving candidate, the reducer shows the raw changes for a substituted title, a contradictory life value or an extra field.

## Reproduction

Run with Rust 1.100.1 and locked dependencies. The storage example creates and removes all fixtures. Select a private temporary filesystem with sufficient room for both source and staged copies.

```sh
cargo test --locked -p formola-core -p formola-store
cargo clippy --locked --all-targets -p formola-core -p formola-store -- -D warnings
cargo build --locked --release -p formola-core --example embedded --example corpus -p formola-store --example stored
target/release/examples/embedded
target/release/examples/corpus 10000 journeys
target/release/examples/stored S
target/release/examples/stored M
target/release/examples/stored archive
```

## Measurement boundaries

Diagnostics use a shared x86-64 Linux host under a four-CPU quota. Multiple agents compiled concurrently. In the first debug S consumer run, typed read median, p95 and maximum were 391, 20,014 and 38,290 µs. Durable writes were 4,216, 27,745 and 80,278 µs. Process descriptor counts returned from four to four. That read p95 exceeds 5 ms. This run exercised the complete synthetic workflow before adding peak counters and median absolute deviations.

The original history regression assertion compared entire pages before and after a write to another issue. Only the workspace-wide sequence advanced from 132 to 133. The corrected test requires that advance and compares the complete response, including all 100 rows. A baseline release build overlapped implementation and attempted to compile the new store against the previous core. That mixed build failed with missing archive and scoped-read symbols. Only matched library and consumer pairs are used below.

The candidate measurements use the isolated SQLite v3 worktree with the shared archive codec. They precede integration with the new enrolled schema and the final adoption, canonical sequence comparison and grouped witness checks. The adoption and changed witness cases were checked separately with regression tests. The isolated core and store run passed 91 tests and one doctest, formatting and all-target Clippy with warnings denied before the last grouped witness change. All five draft integration tests and all-target Clippy passed again after that change. The joined build requires separate evidence.

### Complete-state diagnostics

The [corpus](../../crates/formola-core/examples/corpus.rs) uses seed 41, 10,000 issues and 30,000 provisional mutations. Input SHA-256 is `17c4d676b8cd59c22915534e9e001bdc66ede17af1fb22fe1628a8227c029a3f`. Each fresh process runs the ordinary probes and the same 20 complete journeys per term. The first run used an existing release binary. The paired runs linked the same example sources to the baseline and candidate libraries with Rust 1.100.1, edition 2024, optimization level 3 and stripped symbols. Linux child resource usage covers setup through exit.

| M executable | Peak KiB | CPU s | Wall s | Get p95 µs | Filter p95 µs | History median / p95 / max µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Existing | 187,576 | 4.424 | 6.303 | 45 | 4,133 | 2,050 / 11,026 / 17,883 |
| Baseline | 187,416 | 7.025 | 30.770 | 1,982 | 24,651 | 1,591 / 5,099 / 18,905 |
| Candidate | 181,920 | 5.921 | 9.446 | 29 | 12,369 | 9 / 4,765 / 77,750 |

Time to the first 50 matches or exhaustion includes every continuation. The distant, common and empty journeys took 90, one and 80 calls respectively. Values below use microseconds. Cold work remains visible in the initial observation and the maximum.

| M executable | Distant median / p95 / max | Common median / p95 / max | Miss median / p95 / max |
| --- | ---: | ---: | ---: |
| Existing | 3,762 / 18,051 / 153,973 | 730 / 23,463 / 39,910 | 1,863 / 4,796 / 94,159 |
| Baseline | 10,500 / 176,151 / 202,400 | 649 / 71,976 / 198,729 | 2,247 / 28,338 / 282,371 |
| Candidate | 2,687 / 23,056 / 191,814 | 389 / 2,115 / 72,784 | 1,925 / 8,668 / 309,064 |

Original comparison limits still apply. Initial ordering and history indexing can cost more than repeated reads. Shared CPU contention makes wall-time comparisons inconclusive for reference hardware. Complete in-memory state remains proportional to retained data. Prefer the scoped host for large durable workspaces.

| Stripped binary | Bytes | Added bytes over empty host | SHA-256 |
| --- | ---: | ---: | ---: |
| Empty Rust main | 332,416 | 0 | `6e4e808436b51f091d36a8855c1e9ea53f0bbe1d6a1110a2027665119a5d4a48` |
| Domain baseline | 1,036,176 | 703,760 | `dc92f213a7050a49e332fe114f6ad041343c7b2583db9f4390baeea031b08b7d` |
| Domain candidate | 1,049,112 | 716,696 | `9e176b05a2caa12389304710efc78c030891a9ec21ac5a8c9d2a375567c353a3` |
| SQLite consumer plus probes | 4,425,912 | 4,093,496 | `5e458a1cbff77c1701e21a73435b1411d3c9693c0450d67e25b3a4d4f0764215` |

The domain-only comparison runs the [typed consumer](../../crates/formola-core/examples/embedded.rs), including create, query, conditional edit, stale denial and reread. Only that subset has the 1 MiB incremental ceiling. The storage consumer also links the bundled SQLite library, transfer, draft and measurement code.

### Paired SQLite history review

An independent Rust program created the M fixture once using the [shared seed generator](../../crates/formola-store/examples/support/seed.rs) and the same public create and two update calls per issue as [store_perf](../../crates/formola-store/examples/store_perf.rs). It checkpointed and dropped the handle. Each arm then opened the same private v3 database in a fresh process. Each timed call was `Workspace::edit_draft` with v 1, action `history`, the first issue and the opened incarnation, without an active draft. Every result had exactly operations 3, 2 and 1 for the selected issue in reverse order and no truncation. This isolates the cost of preparing three rows in a large workspace.

| Library | Open µs | 20 calls, median / p95 / max µs | Peak KiB | RSS after close KiB | CPU s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Prior cached library | 44,859 | 12,172,147 / 22,426,506 / 34,017,573 | 213,356 | 213,356 | 101.006 |
| Rebuilt baseline | 55,817 | 8,092,239 / 21,797,632 / 21,804,991 | 213,216 | 213,216 | 64.707 |
| Candidate | 12,242 | 292 / 12,841 / 27,182 | 4,800 | 4,800 | 0.042 |

The extra run with an existing cached library preceded the rebuilt baseline. Both measured releases ran the unchanged public review code. Peak is Linux VmHWM reported after close. These counters are approximate. VmRSS before close was 213,248 KiB in the rebuilt baseline and 4,832 KiB in the candidate. The private fixture ran on tmpfs. After checkpoint and close the database occupied 96,821,248 bytes and sidecars another 40 bytes. Real media latency and power-loss behavior require separate evidence.

The timed loop uses the following request after opening the seeded database, with the same generator imported as `seed`. Issue 1 was created, edited twice and left untouched while the remaining 9,999 issues were created and edited.

```rust
let request = serde_json::json!({
    "v": 1, "action": "history", "issue": seed::reference(1, 0),
    "incarnation": db.incarnation()
});
let mut samples = Vec::new();
for _ in 0..20 {
    let start = std::time::Instant::now();
    let view = db.edit_draft(&request)?;
    samples.push(start.elapsed().as_micros());
    assert_eq!(view["history"]["truncated"], false);
    let items = view["history"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    for (item, n) in items.iter().zip((1..=3).rev()) {
        assert_eq!(item["op"], seed::reference(1, n));
    }
}
```

### Public storage consumer

Each profile starts from a new private directory on tmpfs. S and M use the fixed 100 and 10,000 issue workloads. The separate large-text stress case creates 8,000 issues with 8,192 backslash bytes per body. It requires the regular importer to reject the resulting file at its original size limit before the archive importer succeeds. Every arm checks exact retry after a lost reply, the generation, close and reopen, truncation, grouped text and an import with a new identity. Backups preserve sensitive local state. Restoration copies only portable records into a new binding.

| Fixture | Create µs | Fill ms | Checkpoint µs | Reopen µs | DB bytes | 100-entry review µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| S | 30,893 | 1,520 | 269 | 9,329 | 1,105,920 | 9,163 |
| M | 29,565 | 62,503 | 3,401 | 3,987 | 96,821,248 | 1,501 |
| Large text | 56,947 | 27,413 | 463 | 4,547 | 294,883,328 | 9,044 |

DB bytes above exclude sidecars. After ten warm-ups, each arm measures 200 public reads and alternating complete and reopen writes through the local SQLite commit and continuity update. Times are microseconds in median, median absolute deviation, p95 and maximum order. Each read and command is checked. Storage is memory-backed for this comparison, so the measurements exclude durable physical-media latency.

| Fixture | Read µs | Write µs | Archive bytes | Export ms | Import ms | Backup ms | Restore ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| S | 99 / 17 / 1,002 / 48,575 | 436 / 106 / 14,564 / 34,054 | 348,807 | 173 | 138 | 154 | 312 |
| M | 90 / 16 / 964 / 5,424 | 432 / 115 / 6,137 / 25,938 | 26,971,911 | 23,108 | 17,881 | 18,078 | 16,442 |
| Large text | 143 / 23 / 3,020 / 13,429 | 496 / 125 / 7,024 / 32,853 | 142,492,883 | 45,526 | 77,228 | — | — |

The process RSS samples cover startup, reopen after seeding, interactive use, close after recovery and another 64 open/read/drop cycles. Peaks use Linux VmHWM before transfer and at the end. Descriptor counts are checked after close and at the end. The directory must be removable. Allocator and library pages can remain resident after dropping every handle.

| Fixture | RSS samples KiB | Peaks KiB | 64 cycles ms | Descriptors | Process CPU s |
| --- | ---: | ---: | ---: | ---: | ---: |
| S | 1,988 / 6,504 / 6,504 / 10,296 / 10,296 | 6,504 / 10,296 | 1,397 | 4 / 4 | 2.025 |
| M | 1,836 / 7,240 / 7,240 / 12,328 / 12,328 | 7,244 / 13,936 | 584 | 4 / 4 | 73.209 |
| Large text | 1,924 / 7,804 / 7,208 / 11,488 / 11,488 | 7,688 / 11,488 | 778 | 4 / 4 | 67.560 |

The M typed read and write p95 observations are under 5 and 30 ms. Some read maxima exceed 5 ms and S and large-text write maxima exceed 30 ms. The maximum full-state M history call and distant and missing search journeys also exceed 25 and 100 ms respectively. Those full-state probes include the initial ordering or indexing work and process scheduling. The one-off 100-entry review, backup and archive operations are functional diagnostics. There is no claim of reference qualification or of timing behavior on durable media.

### Additional artifact identities

| Diagnostic | Bytes | SHA-256 |
| --- | ---: | --- |
| Existing corpus | 1,384,928 | `3f2da4c2fe74aaf14cbb8941562132c9a1a951408feec14c8a8199d6b9974cff` |
| Paired baseline corpus | 1,087,496 | `4510fb5fc6223dbe1f3fe265b7647442d3caa00016685855a26c907c80b8e89c` |
| Paired candidate corpus | 1,099,440 | `3d7c16bfaca927b77693e851338b533587580142a6cd0967a57cfab7409a450b` |
| Existing SQLite review | 4,049,464 | `2604ec03243547618e6a4c610973c7bbc7c4928f8e430b0c3ef40cecffbf6dae` |
| Paired baseline SQLite review | 4,049,464 | `8fda16c5142ad6cc9e7fdc078f4d28eb340e614a5802bc9cd249a8f66df176fc` |
| Paired candidate SQLite review | 4,106,424 | `96bac1a6b07edb756f9f43bae7d33b3254a475c70673a5f8c182954a8a3c6031` |
