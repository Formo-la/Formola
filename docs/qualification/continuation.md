# Systems qualification after the paged helper

Start with the [reassessment](reassessment.md) and [host handoff](handoff.md). This record continues [the first qualification](https://github.com/Formo-la/Formola/commit/22c7b4dca5f06ec33927ee6e51dad22b2f7350b9). The final systems revision is [a3cbfad](https://github.com/Formo-la/Formola/commit/a3cbfad13ac87816c1a89d7cbd4b20010755393f). The preceding integration is [f291dde](https://github.com/Formo-la/Formola/commit/f291ddee824bd19d6cc4e8362a24490c6365dc01). The [original budgets](../genesis/budgets.md) and claim boundaries still apply. No protocol version, deployment, paid service, enrollment or release changed.

## What changed on the critical paths

The common cost was repeated work proportional to the workspace. A small operation should pay for the rows that establish authority, the relevant observations and the actual decision. Rust still chooses those rows, validates the request and decides what changes. Keep the complete reader for full verification, exceptional dependency sets, migrations and repair.

* In [IndexedDB](../../apps/web/README.md) the host formerly decoded all issues just to show one page and loaded the entire store on an edit. A generation-bound directory now supplies candidate addresses and negative filters. Each shard covers a stable partition. The transaction checks the header, count, touched row identities and digests. A write includes the new shard hashes, generation, command result and immutable rows. Never apply a speculative delta again after an abort. The differential test compares ordinary frames and every physical snapshot row against the complete codec. The adapter refuses a wrong count, a torn cold index, a changed row digest or an issue with a sequence inconsistent with its sealed directory entry. An issue sequence cannot witness all other record types. Full export checks the authority independently. A valid digest alone cannot authenticate a hostile origin or prevent complete rollback.
* Import now validates a stream of canonical lines including the final counts and digest. The input crosses into Wasm in bounded chunks. The new snapshot writer holds issue keys and materializes bodies as writes drain. The reader still needs the decoded workspace during installation. The Wasm build uses whole-program optimization and size-focused code generation confined to that build. At a3cbfad the test document, notice, JS, worker and Wasm total 334,980 bytes gzip. Wasm accounts for 261,104 bytes against 286,720. A future product document and assets must fit in the same total.
* [Embedding](embedding.md) replaces small per-field trees and untyped retained history with compact, ordered representations. In-process M peak fell from 291,044 KiB to at most 187,496 KiB in the reported corpus. A cold distant traversal still took 440–1,025 ms. With the ordered view and masks the repeated 90-call traversal p95 was 28.7–44.7 ms. The 714.8 ms comparison is for the intermediate ordered build. A complete State is still inappropriate as a routine helper projection.
* [Receiver storage](replica-storage.md) now applies an authenticated page to its checked dependencies. The M child with one synthetic creation took 55.628 ms and 5,272 KiB, compared with 27,043.178 ms and 241,068 KiB for full replay. This is one pair excluding encryption. Both verified the post-commit state. The encrypted control still requires a linear read and reseal. Checkpoint and recovery work can still materialize a complete state. Keep these costs distinct from the [wire and convergence checks](sync.md).
* [Durable drafts](drafts.md) now keep input through restart and a lost acknowledgment. The private generation and original witnesses protect later edits against earlier receipts. Retained group identifiers allow a separate history projection after discard. A deleted issue cannot disclose those values. Group review may need a complete validated view. [Undo and selected copy](embedding.md) use bounded checked dependencies on both devices with a complete-reader fallback. Neither path takes over clipboard access or issues an inverse silently.
* [Native custody](custody.md) binds the private device index to an installation and live session. The parent verifies both the worker file and process before channel I/O. Linux exercised the socket pair and a substitute slot store. A successful hosted Swift build cannot establish device-only Keychain behavior under actual signing. The distributed worker, enrollment and recovery integration are incomplete. Keep them disabled.
* [OpenCode 2.6.3](machines.md) discovered two tools on the authenticated private process lease. Both that bridge and a one-tool control returned an empty cold standalone listing. Keep the failure visible. No conversation-level grant, provider credentials or permission to publish follows from discovery.

## Browser results through f291dde

All M trials used the same 26,876,786-byte synthetic export with SHA-256 `da33ed55e6ef6c065564146bc95118eabf84b35843721b3726a6f8468897de33`. The [offline experiment](hosts.md) closes the loopback listener and switches the context offline. It checks 8,000 open issues, two 50-row pages, 100 rare matches over 40 count calls, local durability and the changed priority across reloads. Each series below passed those checks with no unserved requests. Browser deltas subtract the median blank document from summed child-process proportional memory, sampled at approximately 100 ms intervals. This includes the browser and worker processes and can miss short peaks.

| Chromium M series | Import s | First list on three returns, ms | First edits, ms | Peak delta MiB |
| --- | ---: | --- | --- | ---: |
| Previous checkout | 16.66 | 4,728 / 5,238 / 3,861 | 8,557 / 7,411 / 4,672 | 270.1 |
| First integrated index before size work | 27.79 | 1,253 / 639 / 1,011 | 46 / 42 / 91 | 260.9 |
| f291dde browser during concurrent qualification | 27.38 | 973 / 1,834 / 2,448 | 134 / 324 / 109 | 227.9 |
| Extended A | 11.60 | 275 / 506 / 235 | 37 / 21 / 28 | 182.2 |
| Extended B | 9.95 | 335 / 214 / 194 | 37 / 58 / 26 | 172.4 |

The two extended series additionally timed navigation from the new document's time origin through the first checked page. A took 713 / 743 / 438 ms and B took 531 / 425 / 423 ms. This excludes a production renderer. It is insufficient to approve the 600 ms goal. The third return in each series made 210 further priority changes to the same issue. Every receipt, reread and first 50 were checked. A 100-entry copy reported truncation and an old conditional reversal was rejected as stale.

| Operation | A median / p95, ms | B median / p95, ms |
| --- | ---: | ---: |
| Durable update | 29.4 / 60.7 | 24.9 / 48.0 |
| Get | 15.2 / 38.8 | 12.7 / 27.9 |
| First 50 | 36.7 / 80.7 | 29.5 / 58.5 |

Each column drops ten warmups and uses nearest rank on 200 observations. These are end-to-end browser adapter timings. The in-process 5 ms get, 20 ms filter and 30 ms mutation budgets remain separate. Neither a single fast run nor an unrendered receipt establishes visible response or reference-device conformance.

A third instrumented series timed IndexedDB request callbacks without altering their results. Navigation took 525 / 492 / 417 ms. The 200-operation update / get / list p95 values were 39.4 / 18.2 / 40.7 ms. Median elapsed times through transaction completion were 21.2 / 10.9 / 24.9 ms. The corresponding complete calls took 21.6 / 11.3 / 25.7 ms. The physical count typically returned in 2.7–2.8 ms, concurrently with other reads. Do not sum those overlapping timers. Most elapsed time is inside the transaction, including Rust work. A cache that bypasses the current generation or reports success before durability would invalidate the comparison.

## Native storage through f291dde

Run [capacity.py](../../tests/capacity.py) with the locked release CLI and store generator. Linux x86-64, four shared CPU equivalents, 16 GiB memory ceiling. Seed 41 gives 10,000 issues and 30,000 changes at M, ten times those counts at L. The original and latest M rows below used RAM-backed temporary storage. Compare with the earlier [disk and idle trials](performance.md). The test uses ten warmups, 200 measurements per read, 9,990 or 99,990 measured writes per operation, 100 launches and one distant traversal. Durations below are milliseconds. Treat speed ratios across loads as diagnostic only.

| Trial | Helper peak KiB | Launch p95 | Edit p95 | Filter p95 | Distant first hit | Count |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Earlier published M | 6,244 | 42.520 | 4.904 | 31.361 | 131.534 | 66.173 |
| Integrated M on overlay | 6,000 | 19.407 | 26.551 | 9.365 | 44.317 | 31.129 |
| Published M, first | 6,072 | 10.522 | 1.476 | 4.421 | 16.165 | 10.751 |
| Published M, separate harness | 6,020 | 15.777 | 2.062 | 5.045 | 17.757 | 10.486 |
| Earlier published L | 6,208 | 19.078 | 4.170 | 30.263 | 475.989 | 213.406 |
| Integrated L, first | 6,000 | 63.501 | 3.908 | 39.032 | 269.924 | 156.847 |
| Integrated L, repeat | 6,036 | 18.800 | 3.322 | 31.264 | 622.769 | 283.109 |

The intermediate integrated native binary had SHA-256 `f0e926137bc3d56c8c4daf7b21463f5c9bac413c5162e9895f3a7e01abc093d7`. The f291dde measurement uses `89260de10003daf6a66fb8b8796621f24a4a186081615668061e6eab3e83130f` built from the clean integration checkout. The first published harness inherited an aggregate child peak of 375,084 KiB from a shell that also ran Cargo. Treat that counter as contaminated. The isolated repeat measured 19,840 KiB over child processes. The individual helper values come from their own process records. For the repeat, get / history / near search p95 were 0.707 / 0.133 / 1.349 ms. Create and completion or relabel were 2.163 and 1.994 ms p95. Backup / restore / restored verification took 5.708 / 4.331 / 0.868 seconds.

Physical database plus sidecars remained 101,130,648 bytes at M and 972,792,432 at L. M leaves only 3,726,952 bytes below 100 MiB. The first L backup under contention returned `timeout` at 77.098 seconds overall. The copy step has a 30-second deadline after source verification. The repeat completed backup / restore / verification in 48.571 / 64.357 / 10.919 seconds with a fresh identity and matching content, open count and new revision. Retain the failure and the second L search overrun. A long maintenance operation can exceed a host deadline even when the underlying copy itself fits.

The f291dde CLI independently verified the retained L source and its first restored copy. A second 968,445,952-byte backup took 45.779 seconds. The verification harness first supplied an explicit workspace to the restore setup command. It correctly returned `invalid`. Reissuing setup without that selector produced another distinct registration in 119.876 seconds during a compiler run. Full verification took 11.246 seconds. Both restored copies preserved the selected issue identity, key, title, body, labels and status, changed the revision and returned 80,000 open issues. Peak child memory for the second restore and checks was 29,500 KiB.

## Build and independent controls

[Compiler changes](builds.md) removed a second JSON parser build in the protocol's host graph. An isolated paired check reduced compiler artifacts from 27 to 21 and child CPU time from 55.928 to 33.706 seconds. The schema and generated table remain digest-checked. The default dependency closures are 27 core, 15 protocol, 49 store and 55 CLI packages. All 270 locked registry archives passed the local checksum screen. The revised CI schedule places both unsigned Linux products together on the web runner in a full run. The checks retain the original size limits.

The [first joined hosted run](https://github.com/Formo-la/Formola/actions/runs/50418100785) exposed two portability errors. With umask 0022 the test harness precreated a shared registry directory. The real CLI correctly refused it. The corrected fixture lets the CLI create a private child, and an independent 0755 negative control verifies the refusal. All four CLI controls passed under 0022 and 0077. On Darwin the transfer guard rejected a valid selected path. Validate the existing parent by POSIX identity and inspect the leaf without following links. The new tests reject both a symbolic-link file and a directory alias while retaining the round trip and no-clobber checks. A separate transfer control covers split UTF-8, 65,535 / 65,536 / 65,537-byte chunks, a missing trailer fragment and a transport error.

The [clean-checkout procedures](handoff.md) exercised the command-line oracle, competing writers, uncertain results, recovery and 21 Swift cases. Local reruns reused locked dependencies and the matching helper. Hosted jobs perform checkout and compilation independently. Local evidence also includes 29 Rust sync tests with all three local relay cases enabled, five Rust custody controls with a Swift subprocess, 14 browser tests, both TypeScript checks, Effect and Biome negative controls, the isolated raster probe and all 512 lane-selection sets. No real credentials or service endpoints were used for product tests.

The [full integrated run](https://github.com/Formo-la/Formola/actions/runs/50418716034) passed all nine logical lanes across four groups, contracts and the required aggregate. Its four partial cache restores gave first feedback at 22 seconds. The job timeline spanned 438 seconds and consumed 979 allocated runner seconds. The maximum sampled command tree RSS was 2,045,521,920 bytes. The services group finished last among the four check groups. This is a separate cache class from an exact hit or a miss.

Independent verification compared five downloaded archives with the platform digests, replayed the 74-command aggregate against the clean checkout and verified 116 inner digests for the self-host archive and 110 for the CLI. The unsigned CLI took 4,694,672 bytes for the executable, 2,254,743 for the download and 6,846,105 installed. Its independent process checks covered concurrent writers, lost results, stale edits, retries, denials, Discussion, plans and recovery. The packaged self-host process on loopback passed receipt retry, mailbox, error, restart and isolated restore controls. All five hosted browser test asset digests matched the four f291dde browser series. The package checks do not qualify a public installation channel.

A separate fresh check on a RAM-backed target took 47.483 seconds including Cargo startup. Child CPU was 157.108 seconds across four CPU equivalents. Cargo recorded the bundled SQLite C build from 24.28 through 44.76 seconds. Protocol finished by 37.90 and core by 41.14, followed by completion of rusqlite, the store and CLI at 45.99, 47.12 and 47.45. The check still needs eight hashing targets both as executable build dependencies and as target metadata. A normal CLI build produced no such repeats. Keep the schema check, compiler diagnostics and bundled database. Shared storage or changing linkers alone cannot explain this fresh-check overrun.

### Fresh development graph

Run [feedback.py](../../tools/feedback.py) with `--dev-only` in tracked-only copies. Each sample starts with verified dependency archives, empty targets, separate build and check directories, default profiles and no compiler wrapper. The first row uses `0a3e8c3` with two jobs. The other five are independent four-job runs on `f291dde`. The last two overlapped the browser recovery investigation. The four-job median spans unequal loads. Report seconds except the last column.

| Sample prefix | Clean | Repeat | Check | Repeat check | Private edit | Edited check | Public and client | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| d208ac7d | 97.484 | 0.570 | 69.972 | 0.350 | 2.422 | 0.485 | 2.528 | 721 |
| 86be1c7b | 76.051 | 0.602 | 53.745 | 0.264 | 1.825 | 0.502 | 2.499 | 1,026 |
| 1189e8b3 | 59.824 | 0.365 | 46.217 | 0.518 | 1.101 | 0.267 | 1.708 | 1,010 |
| b8bd20b1 | 56.845 | 0.450 | 41.835 | 0.236 | 1.592 | 0.485 | 2.053 | 1,022 |
| 12d12d03 | 76.186 | 0.310 | 105.126 | 0.727 | 3.410 | 1.469 | 4.154 | 990 |
| 2af0fe78 | 113.013 | 0.353 | 94.135 | 1.415 | 3.367 | 0.472 | 2.311 | 925 |
| Four-job median | 76.051 | 0.365 | 53.745 | 0.518 | 1.825 | 0.485 | 2.311 | 1,010 |

The [cost checker](../../tools/cost.py) flagged all five fresh checks against 35 seconds and one four-job clean build against 90. The two-job trial exceeded both. Identical and private edits were under two and five seconds respectively. Both identical passes rebuilt zero artifacts. The local private edit rebuilt one and the changed public API plus consumer rebuilt two. No compiled cache, new dependency, alternate SQLite build or higher ceiling was adopted.

## Recovery and integrity after the first green run

An additional review found three faults. The [Chromium regressions](../../apps/web/test/browser.test.ts) failed against f291dde. They passed at [1b07702](https://github.com/Formo-la/Formola/commit/1b07702130470c52ce6bf3d626d4d44547cfd71c) with all 15 browser tests. The [Rust cases](../../crates/formola-web/src/directory.rs) exercise partial, complete and fallback readers, a nonmatching text count and both sides of the page cache threshold. All 53 core and browser crate tests passed. Strict Clippy, compiler checks, Effect diagnostics, Biome and their negative controls passed.

* A torn directory could prevent access to a saved draft even when all primary records were intact. The first lookup closed a failed database connection. The fallback verified identity through a new one. The private reader then used the closed connection and returned `busy` on every attempt. Reacquiring the live connection after the lookup restored the exact generation and private text. The damaged index still blocks an ordinary indexed write. An independent export remained available.
* Restoring an earlier valid issue and its digest to the same key allowed a stale edit to overwrite a later one. A key-bound checksum alone cannot establish freshness. Rust now matches issue sequences to the sealed directory before decision or count reduction. With the earlier issue in place, get and overwrite both returned `storage`. Returning the latest row restored the correct title at head 2. This check also applies to unplanned reads with a directory. A complete rollback or a malicious origin remains outside this guarantee.
* A warm writer checked the stored shard keys and cached root but missed changed bytes at an existing key. Now it verifies the physical bytes of every directory shard in the same transaction. Rehashing each page can be expensive. A microprobe in Node 24.22.3 passed 64 pages of 32 KiB into Wasm per iteration, including interop copies. After five warmups the lower median of 40 iterations was 44.51 ms recomputing hashes and 5.00 ms comparing exact bytes. The new cache keeps at most 64 KiB per shard, at most 4 MiB per retained directory. Larger pages use SHA-256. The on-disk digest and format are unchanged. An aborted candidate cannot enter this cache.

During parallel builds the first version with repeated hashing had an M peak delta of 171.5 MiB and update median / p95 of 286.1 / 786.6 ms. Its blank baseline had only four samples. Two quieter trials using exact comparisons had 168.1 / 162.4 MiB peaks and 65.4 / 134.6 and 65.0 / 148.6 ms updates. A third instrumented run measured 64.2 / 166.6 ms and median transaction completion at 63.2 ms. Fetching the directory in one IndexedDB call accounted for 37.8 ms to its success callback. The earlier faster f291dde times omit this integrity check and cannot qualify the revised path.

### Final browser adapter

A Chromium control alternated four ways of retrieving the same 1,725,238 index bytes, all 64 keys and all 64 pages in one read-write transaction. After five warmups per size it retained 50 samples per size. The largest page held 28,291 bytes. A single getAll took 53.85 ms median. Sixteen, eight and one page per request took 28.05, 26.30 and 24.45 ms. Their nearest-rank p95 values were 127.7, 69.8, 60.7 and 78.1 ms in descending group size. The [final adapter](../../apps/web/src/database.ts) uses eight ranges of eight. That choice had the lowest observed upper tail with one eighth as many page requests as individual reads. It preserves all key, byte, root, authority and transaction checks. No disk migration or consumer API change is necessary.

| a3cbfad offline M | Import s | First list, ms | First edit, ms | Navigation through page, ms | Peak delta MiB |
| --- | ---: | --- | --- | --- | ---: |
| A | 7.28 | 219 / 150 / 180 | 66 / 64 / 29 | 390 / 319 / 316 | 174.5 |
| B | 7.28 | 129 / 102 / 141 | 59 / 39 / 34 | 268 / 236 / 272 | 164.1 |
| C with listeners | 6.87 | 286 / 161 / 158 | 80 / 55 / 57 | 430 / 462 / 305 | 167.2 |

| Median / p95, ms | Update | Get | First 50 |
| --- | ---: | ---: | ---: |
| A | 55.0 / 141.0 | 12.2 / 32.9 | 26.8 / 55.2 |
| B | 59.1 / 142.6 | 12.6 / 26.3 | 28.1 / 56.5 |
| C with listeners | 48.7 / 122.5 | 10.8 / 19.4 | 23.1 / 42.2 |

All three series used Chromium 156.0.8078.79 on shared Linux and the same M fixture and extended checks as A and B above. With all nine returns included, the medians from raw timings were 157.8 ms to the first page from request, 56.6 ms for the first edit and 316 ms from navigation through the first checked page. The median callback time of the slowest directory read in C was 30.05 ms and median transaction completion was 47.95 ms. These operations overlap. There is still work proportional to the index bytes on a durable mutation. No ordinary indexed edit in this path loads all issue bodies. Do not remove the integrity check or return a premature receipt to conceal the tail. The test covers an adapter without a renderer. Production frame latency, cold launch trials, idle energy and target-device limits remain open.

## Final hosted checks and package replay

The [complete run for 1b07702](https://github.com/Formo-la/Formola/actions/runs/50421203414) passed all nine logical lanes and the aggregate. It used exact cache hits. Its job timeline was 397 seconds, with 26 seconds to first feedback, 874 allocated runner seconds and a peak sampled command tree of 1,891,053,568 bytes. The [web-only follow-up for a3cbfad](https://github.com/Formo-la/Formola/actions/runs/50421826851) changed only the adapter and its README. The selector chose the web lane. Contracts, the selected checks and the aggregate passed with a partial restore, 28 seconds to first feedback, a 162-second timeline, 156 allocated runner seconds and a sampled peak of 1,638,518,784 bytes. Neither run supplies the 30 comparable observations per cache class for a general claim.

The shell client's storage redirect returned Forbidden. The GitHub connector retrieved the five full-run archives and the final web archive. Independent checks verified their platform digests, the selected inputs and command evidence in two clean checkouts. The two replays verified 74 and eight monitored commands respectively. All five hosted browser asset hashes matched each corresponding local offline series. The final Linux package replay checked all 226 internal hashes. The CLI executable, download and installed sizes were 4,694,928, 2,254,858 and 6,846,361 bytes. The binary SHA-256 was `f48ae0a5a00717ce9b3111a3150a0e59ec03cab389246ff6ee20c13f0b4bab7c`. The downloaded executables passed both independent process suites and the local relay probe. The helper and self-host programs are unsigned. Their sources did not change in the web follow-up.

One more run in a detached a3cbfad checkout paired that downloaded CLI with the earlier f291dde `store_perf` fixture generator. It measured 5,924 KiB for the helper and 11.263 ms p95 across 100 warm launches. First page from the helper took 10.275 ms. M physical bytes again totaled 101,130,648. This run's backup / restore / verification took 3.981 / 3.659 / 0.789 seconds with fresh identity and checked content. The aggregate child high-water mark was 19,712 KiB. The store operations in this trial belong to the separate fixture generator. Use the packaged CLI result only for the process and recovery measurements.

The accompanying private evidence archive `Formola-systems-continuation.zip` has SHA-256 `376f3c7f204991c28dc85d3ab1066c9e7d5271d547813f052de92d3d3c97473f`. It contains the measured command samples, code revision list, browser and range probes, selected test results, timing data, hosted receipts and internal SHA256SUMS. It excludes the packaged programs, private workspace databases and user data. The checksums are unsigned.

## Systems decision and handoff

**Qualified for isolated non-visual use with synthetic data. Production interface integration and distribution remain gated.** The [host handoff](handoff.md) defines the entry points, setup, changes, recovery, capability limits and disabled operations. Keep commands, stale checks, receipt reconciliation, witness selection and authorization in the supplied systems components. An interface must never patch the database, synthesize success or supply missing business rules.

The [236-row register](trace.md) and [five revised decisions](reassessment.md) yield 45 verified slices, 120 partial, eight inadequately verified, three incorrect claims, two missing distribution claims, nine externally blocked and 49 outside this scope. These are mixed requirements, parity rows, rules and claims. The incorrect claims CL06, CL16 and CL20 remain retired. The system has observable metadata, local plaintext and external processes with their own OS privileges. CL07 and CL08 lack a public release and verified channel installation. The new failure tests strengthen existing partial rows without implying wider coverage.

* **Engineering still owned by systems.** Retain open findings for the browser mutation tail, full installation, export, history and recovery memory, L search and maintenance variability, encrypted control rewrite, and fresh build checks. Signed worker packaging and client-side lifecycle wiring for enrollment, recovery, browser custody and provider grants are still incomplete. An authenticated OpenCode process listing cannot establish one-shot or conversation compatibility. Keep those capabilities disabled.
* **External or separately authorized evidence.** Reference Linux and Mac devices, installed Safari and mobile trials, actual signing and device-only Keychain behavior, provider permission and account tests, pilot metering, independent security and rights review and distribution authorization remain separate prerequisites. A hosted compiler or loopback test cannot stand in for them. The comparative CI history and reference sessions required for timing approval are incomplete.
* **Scope preserved.** No graphical or terminal presentation, deployment, infrastructure provisioning, public release, real enrollment, live provider integration, new tag or change to Genesis, the Bible or repository visibility was made.
