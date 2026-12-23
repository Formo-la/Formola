# What the systems cost

[PERF-01 through PERF-06](../genesis/budgets.md) retain their original ceilings and reference machines. The host was shared x86-64 Linux 6.18.64 with a four-CPU quota, concurrent compiler, service and browser work, no reboot control, and no power or display instrumentation. A high tail on this host is evidence of a risk. A low result does not authorize a claim on the Intel N100, M1 or a production browser. Retain failed runs. Compare absolute values before interpreting a speedup.

Use [the native test](../../tests/capacity.py), [generator](../../crates/formola-store/examples/store_perf.rs) and [stress trace](../../tests/stress.py). See [the storage decisions](storage.md) for commands. Each seed-41 issue gets a create and two durable changes, including one status or label change. M ends with 8,000 open and 100 distant hits. L ends with 80,000 and 1,000 respectively. Durations include commit and local continuity where applicable. The fixture probes drop ten warmups per operation. Warm command latency includes 50 rows, decoding and clean exit over 100 new processes after the initial invocation. The helper high-water sample comes from its own process after hello and the first page. It excludes the generator and the unrelated cost of explicit maintenance. RAM-backed tests isolate software cost. They cannot evaluate installed SSD persistence or power loss.

## Reproduce and challenge the first result

These are actual [original observations](../systems/results.md) and the first joined paged candidate. S and M used the default temporary directory on the local overlay. L used a RAM-backed directory in this series. Do not pair the timings as a controlled hardware comparison. Compare M helper memory to 40 MiB. M warm process launch and search target 50 and 100 ms. The first M baseline had only five launches.

| Measurement | Original M | S paged | M paged | L paged |
| --- | ---: | ---: | ---: | ---: |
| Database plus sidecars, bytes | 97,263,952 | 5,341,160 | 101,130,648 | 972,792,432 |
| Helper high water, KiB | 327,608 | 6,144 | 6,224 | 6,180 |
| Helper hello / first 50, ms from spawn | 3,730.962 / 3,800.124 | 94.661 / 105.334 | 66.020 / 103.573 | 97.780 / 122.963 |
| Warm CLI median / p95, ms | 4,263.742 / insufficient | 142.934 / 626.761 | 87.010 / 288.253 | 104.974 / 188.081 |
| Create / edit / finish or relabel p95, ms | 23.769 / 24.384 / 24.193 | 82.954 / 81.525 / 110.252 | 77.860 / 75.777 / 76.004 | 24.579 / 23.845 / 23.747 |
| Get / history / filtered p95, ms | 0.090 / 14.801 / 26.876 | 0.180 / 2.161 / 6.805 | 16.108 / 15.242 / 132.256 | 4.426 / 1.970 / 421.282 |
| Near hit p95, ms | 19.079 | 5.203 | 34.323 | 3.695 |
| Distant first hit, ms / calls | 608.592 / 81 | 0.264 / 1 | 554.531 / 81 | 1,216.617 / 801 |

The extra M disk cost was 3,866,696 bytes. The measured 100 MiB margin after passive checkpoint was only 3,726,952 bytes. Records occupied 82,128,896 bytes, their automatic index 5,312,512 and the history lookup 2,265,088. L had 100,949,392 bytes below 1 GiB. These figures exclude backups, old snapshots held by active readers and temporary files. The checked first page stopped scaling with the full history. M had 30,000 receipts, 30,000 events, 30,000 history entries and 10,000 issues. The unfiltered page used the ordered status index, the next range used the sequence bound, history used its expression index. Transaction time still varies with filesystem scheduling.

The M overlay run remained idle after a 60-second settle for 600.075 seconds. Both samples had three threads, two CPU ticks (100 Hz), 17 context switches, zero disk bytes read and 32,768 bytes written in total. No sampled counter increased. This measures a local helper. It does not count kernel wakeups, a minimized window or enrolled traffic. S backup / restore / verify took 0.434 / 0.488 / 0.110 s. M took 26.606 / 29.969 / 6.202 s. Recovered issue, counts, fresh identity and rotated revision agreed. The M child high water across setup, launch and recovery was 19,328 KiB.

L verified in 111.009 s and the generator plus command maximum reached 80,560 KiB. The online backup exited 6 during private WAL staging. The incomplete copy had reached roughly 762 MiB. This exit includes busy and timeout. The harness discarded the error envelope, so the exact code is unknown. The timing and file growth implicated the 30 s copy limit. The corrected probe now retains the sanitized failure code. A separate offline copy of the checkpointed database, with an empty WAL, was reserved for an independent restoration trial. A copied file has no installation authority.

## Engineering checks

* Warming a second SQLite catalog by executing all migrations on every process open had no benefit after fingerprint review. Derive each hash in an isolated test. The running process checks the actual schema against those bytes. On the later M RAM-backed probe the first distant hit was 28.440 ms over 81 calls. The new count took 34.157 ms over 40 calls. Get / history / filter p95 were 1.295 / 0.133 / 29.994 ms. Create / edit / complete or relabel p95 were 8.554 / 6.794 / 7.580 ms. Warm launch was 68.762 / 168.329 ms median and p95. Helper high water was 6,208 KiB. The faster workload still missed the launch and filtered-view goals.
* An independent in-memory query plan with 1,024 issues required 12,837 SQLite VM steps to get the first 256 count candidates because an index on active rows induced a sort. A primary-key seek took 1,811. A second reviewer compared 56 scans including exact boundaries, absent labels, interleaving and cold resumes. On the actual L database a label total needed about 960,000 VM steps with the default plan and 110,000 via the label IDs and UUID lookup. For the page itself, the ordered index stopped at 50 results after about 39,000 steps versus 115,000 with the forced lookup. Only change the count plan. Those counters use Python SQLite 3.53.1 with a 1,000-instruction progress callback for L.
* Two isolated copies of the same L file per requested mode took 34.47 / 21.84 seconds after requesting a rollback journal and 11.03 / 16.10 seconds after requesting WAL before final checkpoint. All four destinations reported WAL after copying. The effective journal mode during each step was not recorded. The corresponding totals for the requested WAL pair including checkpoint were 34.61 / 52.93 seconds. This cannot establish a speed advantage for one journal mode. Retain the existing WAL semantics, pin one read transaction across steps to prevent writer-induced restarts and keep the original deadline. The timing spread does not establish that a concurrent writer caused the first failure.
* The first mixed trace previously stopped on memory before operating. The paged candidate at `4d77719` ran eight helper clients for 900.196 s, at most 50 frames per rolling second. All 5,153 accepted operations matched the durable receipt set after reopen and the head advanced exactly 5,153. There were 10,304 stale rejections, one cancellation and one discarded response later reconciled. Peak individual high water was 6,136 KiB and peak sum of RSS was 48,828 KiB, including shared pages. This was an intermediate release binary with independent hashes. Treat it separately from later runs.

See the [browser](hosts.md), [optional clients](machines.md), [server](services.md) and [compilation evidence](ci.md) for complete boundary costs, external prerequisites and unqualified profiles.

## Joined verification

| Stage | Scope | Observed result |
| --- | --- | --- |
| `a83558773fd31213e5ab1e7f25771b1d7232370b` | Clean tracked checkout, offline Rust tests, Clippy, independent CLI and Rust writer. Release M helpers, eight in parallel. | 900.044 s mixed load. All 5,201 committed receipts matched after reopen. Head delta 5,201, 10,393 stale, 8 busy, 1 stale after busy, 1 cancelled and 1 lost acknowledgment reconciled. No more than 50 reserved frames in any sliding second. Peak 6,124 KiB per process, 48,240 KiB summed RSS. |
| `87adccd` | Fresh checkout after count, fault and outbox changes, reused compiler outputs. | 33 domain tests, 23 store tests, 4 SQLite workflows, 4 Rust browser tests, protocol, CLI, doctests, Clippy and both independent Python callers passed. Initial native invocation lacked Swift on PATH. The separate native run used Swift 6.2.3. |
| `a44d723` through `4535b07` | Protected-table controls, sender prefix checks and checked-domain tests. | 33 domain tests, 24 store tests including queue deletion and reordering, 4 SQLite workflows and store example passed. A separate Swift package run passed four tests with real child processes and wrong-peer fixtures. |
| `dd41374af4a4547afc2d018af2d23a7a52490b82` | Label plan and stable backup snapshot. | All 24 store tests, 4 workflows, doctest, Clippy and independent headless and qualification callers passed. |

The full attempt logs for the two pressure trials hash to `21aa0ede241e7098c8bc66a672438151eeef80b2be46896ca9c63816a771ea4a` and `f026ea8f52be60022204525474f69ff673f92f1e3fd4b2e96f97699a86fc2ec6` respectively. The first CLI SHA-256 was `eb0fa8fd13655099ddad6d1d15706012f0924905373d56c5c54db7601c44ba4c`. Use the second run's source, lock, schema and executable digests to distinguish the later path. Both predate the final protected-table triggers and enrollment changes. Neither trace tests the simultaneous behavior of a launched visual shell and a replica.

### Exact build and direct embedding

For the implementation at `dd41374`, a locked release build produced a 5,210,528-byte CLI, 4,485,640 stripped and 2,088,262 gzip after stripping. Its local unstripped SHA-256 was `0f33ec64059e742c826084e841b752ce6b622a22f6e3438626a92a6583aa54b8`. The [embedded operations](../../crates/formola-core/examples/embedded.rs) linked into a 1,017,000-byte stripped executable compared with 332,416 bytes for an empty release Rust host, a difference of 684,584 bytes. Both executables ran. This measures a consumer that uses a particular subset, excluding SQLite. Neither binary alone measures delivery, dependencies installed on a fresh machine or fonts.

The [pure corpus](../../crates/formola-core/examples/corpus.rs) builds its own state using three decisions per issue. The M input digest was `17c4d676b8cd59c22915534e9e001bdc66ede17af1fb22fe1628a8227c029a3f`. The native store and browser generators have distinct inputs and hashes. Setup took 0.213 s on S and 11.427 s on M. At M, process high water reached 291,104 KiB using wait4, including setup. Over 20 decisions each, p95 get, filter, history and rare query were 0.070, 129.315, 116.797 and 434.085 ms. These rare calls measure a candidate window, not a complete distant hit. A small binary can still retain a large caller-owned state. For long histories use the native store. Full snapshots remain costly in direct memory, the browser and replication.

### Browser on the revised contract

Current first-party client and worker compressed to 42,568 and 20,805 bytes in the headless build, with Wasm 247,897 bytes. Stock TypeScript, Effect diagnostics, Biome, the intentional failures, 10 Vitest checks and the isolated PNG projection passed. On Chromium 156.0.8078.79 a new 26,876,786-byte [M import and reload trial](hosts.md) took 27.793 s for 10,472 writes and one committed entry. It used the real public client and fresh profile. The three offline reloads each showed 8,000 open, two pages of 50, all 100 rare hits from 40 separate count calls, a read, a durable priority change and its checked reread. No unserved route was reported. The next two reloads observed the previous change.

| End-to-end ms | First | Second | Third |
| --- | ---: | ---: | ---: |
| First view | 6,881.3 | 6,234.4 | 7,882.2 |
| Next page | 130.2 | 81.0 | 168.4 |
| Get | 60.0 | 23.8 | 43.8 |
| Complete count | 1,769.6 | 779.7 | 1,557.3 |
| Edit to receipt | 8,246.3 | 13,669.7 | 15,400.2 |
| Check read | 404.0 | 198.6 | 91.8 |

The harness explicitly used the 30-second request bound. A shorter deadline can fail. Browsing still decodes the issue projection and the first edit upgrades to a complete handle. The earlier 266 MiB prepared-workspace process-tree delta and real import timeouts remain material. Do not treat a successful M trial as browser scale acceptance.

## Repeat on the joined store

The [native, recovery, embedding and browser sample record](runs/cd4e312c27ae399bbcfd7b96fee041f4bff94465dd7e3f5478b013886ba4b180.json) includes early failures, successful repeats, full 100-launch vectors and binary digests. The generator reports summary statistics for operations. Raw operation-level timings were not retained. Do not use these as three matched reference sessions.

The quarantined L file from the failed backup was 968,445,952 bytes. Restoring it as an independent installation took 286.482 s. Verification succeeded. A new 452,141,056-byte backup of that fork took 116.428 s and a second restore took 133.261 s. Both forks had 80,000 open issues, matching COR-100 and different identities and revisions. Removed local-only rows explain why the fork backup shrank. This shows salvage from the explicitly retained file. It does not authenticate the original.

At `dd41374` a fresh L online backup of 968,445,952 bytes completed in 49.518 s including full checks around the separately bounded copy. Restore took 57.008 s and the new installation verified in 14.446 s. M backup, restore and verify took 9.601, 12.114 and 1.341 s. All three sizes recovered. Each used a fresh RAM-backed directory.

| Joined release | S | M | L |
| --- | ---: | ---: | ---: |
| Warm 50 plus exit median / p95 ms | 23.320 / 49.280 | 18.712 / 42.520 | 9.384 / 19.078 |
| Helper KiB | 6,180 | 6,244 | 6,208 |
| Filtered p95 ms | 3.744 | 31.361 | 30.263 |
| First distant hit / complete count ms | 0.343 / 0.152 | 131.534 / 66.173 | 475.989 / 213.406 |
| Maximum child KiB through recovery | 19,272 | 19,460 | 80,516 |

In a separate M diagnostic, 100 interleaved invocations of system true, CLI help and the page returned and exited in median 3.010, 3.667 and 11.758 ms and p95 5.219, 8.389 and 22.194 ms. Median child CPU was 1.840, 3.056 and 10.426 ms. This clocks the stdout and exit boundary before Python decoding. All 100 pages were also decoded and checked. The quicker L launches and the variation in M results reflect changing contention. Warm startup has improved substantially. A single fit against a target gives no repeatability assurance.

## Final browser controls

The integration tree at `604bbbe` passed the Rust ABI tests, regenerated bindings, both TypeScript checks, all ten browser tests and the PNG projection. Two further Chromium 156.0.8078.79 trials used the [same public import and offline driver](hosts.md), a fresh profile, a 30 s request deadline and the same M content. Add entry and exit timestamps around each navigation. At the supervisor, read Linux proportional set size for every live descendant of the Node harness, including the browser, renderer, worker hosts, utility and GPU processes. Wait 100 ms after each sweep. This excludes the Node harness and synthetic loopback fixture server. A sweep is non-atomic and can miss peaks.

| Trial | Import ms / writes | First list ms in reload order | Edit ms in reload order | Total peak / delta MiB |
| --- | ---: | --- | --- | --- |
| Denying server, blank tab baseline | 19,881.5 / 10,472 | 3,530.3 · 2,743.9 · 3,749.1 | 6,201.3 · 4,872.1 · 5,035.8 | 546.67 / 301.56 |
| Closed server, loaded empty document baseline | 11,888.8 / 10,472 | 3,234.8 · 3,599.8 · 2,963.9 | 6,130.6 · 5,179.0 · 4,823.5 | 541.58 / 282.50 |

The first diagnostic supervisor failed its extra no-request assertion. The browser made three refused requests, all for `/worker.js`, while offline emulation was active. The application checks passed. The [isolated update control](hosts.md) can produce this behavior. Do not promise zero browser traffic on navigation. In the second run wait for worker takeover, close the listening socket and existing connections, confirm the server has stopped and repeat all three reloads. This removed the possibility of a live origin answering a request. In each run there was exactly one registered import. Every offline view returned 8,000 open and 50 rows on each of two pages. All six complete counts returned 100 matches in 40 requests. Both sequences began at priority none, then observed urgent and high after preceding acknowledgments. The supervisor recorded 268 and 250 process-tree samples, with seven and eight in the respective 1.8 s baseline windows. The differing baselines prevent interpreting their delta difference as an improvement.

The first browser view still loads all checked issue rows. An edit discards the partial view and verifies a full state including the operation history. Reusing the read projection for a mutation without reading authoritative receipts risks applying an operation twice. Limiting reads to the first 50 rows without a generation-bound index can silently lose matches or produce wrong counts. Keep the 600 ms and 200 MiB gates open. Any correction must retain cross-tab revision checks, rollback on abort, exact retry and compatibility with stored format 2.

## Final native checks

The final local CLI at `6ef54945563507f6fa312b31ec4f9ca4d33f319e` was 5,220,376 bytes, 4,494,216 stripped and 2,092,584 after gzip. A second paired check of the embedded consumer used 1,017,256 stripped bytes against the empty host's 332,416, a difference of 684,840. The direct M corpus matched its input digest and again reached 291,108 KiB including setup. Its 20-operation p95 get, history, filtered page and single rare window were 0.043, 27.490, 161.913 and 98.847 ms. The compact SQLite reference check does not reduce the size of a full caller-owned Rust state.

The [final launch series and capacity record](runs/native.md) preserves 100 warm samples per case. The full database, index and sidecar footprint stayed at 101,130,648 bytes on M and 972,792,432 on L. The first compact L pass reached 30,248 KiB across all children including maintenance, down from 80,516. Backup, restore and verify took 100.713, 105.122 and 15.962 seconds. It ran under contention. This memory improvement cannot be presented as a backup speedup.

The final disk M check measured 6,244 KiB helper high water and 34.7455 ms median command time. The measured p95 was 58.396 ms against 50. Filtering p95 was 22.574 ms against 20. The distant hit took 80.819 ms through 81 calls. It would be incorrect to report the 100 ms search objective as reliably met across these runs. The earlier helper and median launch observations were about 52 and 123 times larger respectively. These are descriptive ratios across unlike sessions. Hardware, cold starts, load and the original five-launch baseline limit the comparison.

The final RAM-backed M launch series measured 10.5635 ms median and 22.851 ms p95. Its L run needed 30,396 KiB across generation and recovery and returned a first distant hit in 759.807 ms, missing 500 ms. An independent consumer then restored a separate installation from the freshly made L backup. Across [200 full searches](runs/native.md) after ten warmups, median was 187.4605 ms, p95 414.396 ms, maximum 679.888 ms. Five exceeded 500 ms. Each search traversed 801 pages to reach the first match. These are in-process timings in a restored fork without the original local event and receipt collections. The measurements do not cover sending 801 individual IPC requests. Retain the failed original observation.

## With accounts and sync, against main

22 December 2026, for PERF-01, PERF-02 and PERF-04. The engine and the sync crate at `6005da4` ran against main at `3ffd67b` by turns, on the same shared x86-64 Linux machine with four CPUs. Local work used the release build of [`stored`](../../crates/formola-store/examples/stored.rs) with the M fixture of 10,000 issues, five runs each. Values are medians, with the range in brackets.

| M fixture | Main | With accounts and sync | Budget |
| --- | ---: | ---: | ---: |
| Create, ms | 12.8 (11.1 to 14.6) | 11.6 (9.9 to 12.2) | 30 |
| History page, ms | 1.0 (0.9 to 1.5) | 1.3 (1.0 to 1.4) | 25 |
| Reopen, ms | 1.1 (0.9 to 1.3) | 1.3 (1.1 to 1.4) | |
| Read, median of 200, µs | 110 (75 to 121) | 101 (75 to 116) | 5,000 |
| Write, median of 200, µs | 947 (764 to 956) | 858 (771 to 951) | 30,000 |
| Export, s | 1.74 (1.52 to 2.15) | 1.67 (1.56 to 1.88) | |
| Import, s | 1.96 (1.76 to 2.21) | 1.81 (1.65 to 2.00) | |
| Peak memory, KiB | 14,972 | 15,080 | |
| Database, bytes | 96,825,344 | 96,825,344 | 104,857,600 |

Every range overlaps, so this shows no regression and no gain.

For the encrypted side `catch_up` in [the joined tests](../../crates/formola-sync/src/e2e.rs) lets two devices exchange 100 small edits of the S fixture through a real relay, three runs each. It took 0.296, 0.316 and 0.323 s on main and 0.288, 0.314 and 0.353 s here, against a budget of 3 s. At most 46,848 bytes went in one direction before and 46,847 after, against 98,304. The device's own pages took 151 to 162 reads and 246 to 256 writes on main, and 92 to 94 reads and 126 to 128 writes here. These are debug builds on a shared machine, fit for a comparison and not for a promise.

The browser package is 282,998 gzip bytes at `ab1968c`, 3,722 under its budget of 286,720.
