# Offline browser evidence

[Implementation](../../apps/web/README.md) · [Rust planner](indexed-closure.md) · [original budget](../genesis/budgets.md) · [raw trials](closure-browser.jsonl) · [statistics](closure-statistics.json)

## Reproduction

Build the [matching headless client](handoff.md) and run the release [generator](../../crates/formola-core/examples/corpus.rs) with seed 41. For each of 100, 10000 and 100000 redirect `cargo run --release --locked -p formola-core --example corpus -- 10000 archive` into a separate private temporary file, substituting the selected issue count. Verify the following SHA-256 digests before comparing results. Each starts with three operations per issue.

| Issues | Portable input SHA-256 |
| ---: | --- |
| 100 | `7f89bb9041f0aad23cb3b4c76415e29fdb4a0bc0be1d538c8d734a65d3dda397` |
| 10,000 | `da33ed55e6ef6c065564146bc95118eabf84b35843721b3726a6f8468897de33` |
| 100,000 | `11bc00d1de08dc05d2568ec2ebd896abeba8b8b01e206ce6eaa5c0479bbc4e3a` |

In `apps/web` run `python3 tools/capacity.py PATH 10000 --file --profile` with the corresponding size and path. Repeat in independent profiles. [The driver](../../apps/web/tools/capacity.py) uses [the public consumer](../../apps/web/test/capacity.mjs). It runs a disposable local server, stages a verified import, installs the real worker, closes the listener, switches offline, restarts Chromium three times with the same on-disk profile and reads the preceding edit on each return. It requires 50 rows, expected open totals, a complete rare count through every continuation, local durability receipts, read-after-write agreement, history, draft history and a one-entry changes tail. Export validates issue and history counts at the trailer. Small data tests separately compare every output byte and challenge interruption, quota handling, authority, damaged pages and stale operations. No real account or application content is present.

The M loop makes 210 update/get/list triples, checks each response and retains the last 200 for timing. The first ten remain in the raw data. It also checks truncated reviewed copy and stale Undo. An update includes the client call through strict transaction completion and decoded reply. No time is credited for speculative state. Navigation ends at the first checked result, without a rendered frame. A count traverses the complete matching population. Its duration cannot establish the first-page search budget.

The test machine ran shared Linux x86-64, four CPU quota, Chromium 156.0.8078.79 headless and a 1280 by 800 viewport. The monitor gathers descendant PSS and RSS in bytes approximately every 100 ms plus sampling cost. Peak delta subtracts median blank-browser process-tree PSS from the maximum observed PSS. It includes the browser and its children, excludes the Node driver and cannot establish a charged OS high-water mark. Per-phase data uses the start of each OS sample. No manual garbage collection, hidden reset, quota increase or discarded slow call. Persistent tests measure the on-disk IndexedDB subtree after exit. The output destination, worker cache and duplicate browser files are separate from that subtree. Storage retention under eviction, Safari and on-device energy remain unverified.

## Why the changes matter

The [earlier series](continuation.md) on the same M data reported update p95 of 122.5–142.6 ms. Those were temporary contexts and used the single-buffer API. New A and B use that boundary. The first persistent trial M exposed a second cost. Checking physical cardinality in Chromium with an on-disk profile can dominate even a dependency-scoped operation. A separate isolated 10,000-issue experiment measured a 144.3 ms median range count. Cursor advance, secondary-index count and fetching every key did not improve it. Grouping rows reduced the number of physical records. Rewriting a whole group for every edit would amplify scattered writes. See the [disposable controls](closure-storage.json).

The browser now checks a compact directory and only the affected image data on ordinary writes. A base issue page contains at most 128 rows and 256 KiB. Single edits write individual replacements. Each page shares one allocation across typed views for structured clone. Integrity remains per row. Reads merge according to the original Rust plan. Compaction verifies the full generation, packs complete intervals, rechecks physical count and commits only after matching the prior seal. A deliberate abort during the second interval rolled back the complete replacement. A second [regression test](../../apps/web/test/browser.test.ts) inserted 129 individual rows inside one three-issue base interval, then compacted across the 128-row cut. It checked identical archive bytes and counted all 132 rows before and after reopening. The complete browser suite passed 20 tests. Repair without compaction never rewrites primary rows.

History stores up to 256 changes per page, using all 256 existing byte offsets, with a 256 KiB payload bound. Small appended changes remain independently committed. The history reader starts at the first covering page and stops at the end of the logical window. Old 64-entry pages, partial final pages, a following append, a damaged group, a missing interval and mixed layouts are covered by [Rust tests](../../crates/formola-web/src/lib.rs). A cold text continuation replays the verified prefix and releases each drained group's byte charge. No untrusted subtotal enters the count.

A completed L Blob was large enough to overshoot the entire memory budget. An intermediate file writer kept a bounded list of Blob references but browser-process copies outlived writes. The final file path drains owned Wasm output directly, respects backpressure and checks the same generation after every break. No file close is attempted until the full transfer, including trailer and physical count, passes. The swap file is discarded on failure before close. This does not promise protection against another program replacing a selected path.

## Trial ledger

Each JSON line contains a trial name, asset hashes, fixture identity, client observations, the complete process-tree time series and exit status. The companion statistics give median, nearest-rank p95, maximum and population standard deviation. Rates on shared hardware vary substantially. Some development probes overlapped other tests. Keep those observations separate from the sequential repetitions. Comparisons across different contexts, CPU load, APIs or page layouts are diagnostics only.

| Trial | Boundary or change | M update / get / list p95, ms | Peak delta MiB |
| --- | --- | --- | ---: |
| S, S2 | Earlier 100-issue profile checks | — | 76.65, 34.45 |
| A, B | Single buffer, temporary context | 83.5 / 29.5 / 64.7 and 76 / 26.2 / 54 | 164.13, 164.00 |
| M | Disk, original individual issues, 10,609 add calls | 389.9 / 321.3 / 379.9 | 188.49 |
| File | Temporary context, intermediate file output | 51.6 / 20.1 / 52.6 | 241.59 |
| Packed | Disk, base issue pages, 694 adds | 97.8 / 74.9 / 90.9 | 128.29 |
| 256 | Bounded history groups, 345 adds, concurrent load | 87.5 / 29.4 / 66.7 | 201.95 |
| Q, Q2 | Isolated disk repeats before shared page backing | 24.6 / 10.3 / 21.6 and 17.9 / 8.6 / 17.5 | 216.09, 220.93 |
| S3 | Direct file output on S | — | 22.95 |
| R, R2, R3 | `cfdeb85`, independent disk profiles | 22.2 / 8.3 / 17.6, 19.3 / 6.7 / 16.0 and 27.2 / 10.3 / 24.7 | 198.51, 204.47, 199.01 |
| R4 | `cfdeb85`, S, three process restarts | — | 55.89 |

The [earlier release check](closure-first-ci.json) and [joined run](closure-joined-ci.json) retain their own source inputs. At `cfdeb85` the headless document used 137 compressed bytes, JS 55,153, worker 20,858, notices 4,545 and Wasm 286,248. Wasm leaves only 472 bytes under its separate ceiling. No fonts or rendered surface are included. The M profiles all exported 10,000 issues and 30,213 history entries. The repeated mutation tail fits 30 ms in the three sequential trials. First post-restart edits, gets, lists and peak memory are not uniformly within the specified limits.

## Capacity and cost of complete verification

| L run | Physical adds during import | Import s | Median first request ms | Median full rare count ms | Ordinary peak MiB | Peak through export MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| L, temporary, one returned Blob | 104,899 | 313.32 | 5,984 | 24,384 | 287.85 | 561.19 |
| LP, persistent, file via intermediate Blobs | 5,743 | 72.18 | 4,173 | 85,175 | 229.74 | 398.25 |
| Direct, persistent, owned buffers | 2,255 | 34.22 | 3,316 | 25,620 | 264.59 | 335.58 |
| LJoined, persistent, `cfdeb85` | 2,255 | 38.47 | 1,891 | 22,284 | 192.09 | 244.43 |

Each retained the three new edits. The last profile exported 269,356,873 bytes, 100,000 issues and 300,003 history entries in 30.68 s. IndexedDB occupied 27,864,569 bytes at exit. The initial and final L blank PSS medians were 281.1 and 283.9 MiB. The LP and Direct runs overlapped other work and show lower blank medians of 218.5 and 222.4 MiB. Absolute observed browser-tree peaks in trial order were 842.3, 616.8, 558.0 and 528.3 MiB. The result crossed below the original 384 MiB delta threshold on the file path. A Blob-returning caller still bears the cost of retaining a complete backup.

Every full rare count completed exactly 391 continuable windows on L and found 1,000 matches. A packet crossing an offline restart must repeat verified work. The host still checks cardinality in each transaction to catch a missing unrelated record even on a warm projection. Grouped records reduce that cost. Long-lived individual deltas can increase it. On LJoined the first requests took 1.89, 1.86 and 2.41 s. The durability checks took 109, 108 and 166 ms for the initial edit on each return. Capacity is established on this test system. These measurements do not demonstrate interactive L performance or certification of the browser channel.

### Last comparison

A disposable variant of `cfdeb85` probed for individual replacement keys before opening a base page. For a group containing at least four requested issues it fetched at most the number requested plus one key between the first and last IDs. With a complete result it queried only the individual keys present. Overflow fell back to all exact points. No body, digest or authority check was removed. The extra branch can reduce absent lookups but adds an extra round trip, including before a dense fallback.

| Independent disk profile, in order | Update median / p95 ms | Get median / p95 ms | List median / p95 ms | Peak MiB |
| --- | ---: | ---: | ---: | ---: |
| Sparse1 | 11.60 / 25.1 | 4.40 / 10.5 | 9.00 / 20.9 | 205.67 |
| Control, published code | 11.20 / 20.0 | 4.10 / 8.2 | 10.20 / 19.8 | 201.08 |
| Sparse2 | 10.40 / 19.1 | 3.70 / 7.8 | 8.15 / 14.2 | 198.51 |

Keep the simpler point reads. Both alternative medians improved for lists, but their tails straddled the control. Neither solved the 5 ms get limit or established a reliable memory improvement. The fourth published M run reproduced sub-30 ms update p95 and also exceeded 200 MiB. Do not suppress cardinality checks or skip damaged records in response to these costs.

## Published build across six profiles

A [second request-order comparison](runs/dispatch.md) included two additional published control profiles. Across R, R2, R3, Control and both Published columns, the same client and Wasm hashes served six independent disk profiles. Together the profiles supplied 18 process restarts, 1,200 measured triples and six sampled maxima. Warm-up operations still count toward export totals. Keep the per-profile tails above, even where a pooled result fits.

| Measurement | Median | p95 | Maximum | Population SD | Target |
| --- | ---: | ---: | ---: | ---: | ---: |
| Update through commit, ms | 10.70 | 21.70 | 98.80 | 6.44 | 30 |
| Get, ms | 3.70 | 7.90 | 86.50 | 4.11 | 5 |
| First 50, ms | 9.60 | 18.10 | 94.80 | 5.54 | 20 |
| Navigation through first result, ms | 435.15 | 599.70 | 599.70 | 59.66 | 600 before visual qualification |
| First edit after restart, ms | 24.25 | 42.70 | 42.70 | 6.58 | 30 |
| Peak process-tree delta, MiB | 200.87 | 204.60 | 204.60 | 2.39 | 200 peak |

Earlier scheduling alone did not solve the read tail. The two variants each recorded 6.8 ms get p95. They also start storage work before the registry result is known. Keep the current ordering and the failed read and memory gates.
