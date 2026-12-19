# Persistent browser comparison

[Decision, source assessment and commands](../../genesis/research/browser-database.md) · [raw observations](simplify-browser.jsonl) · [previous trials](../closure-browser.md) · [limits](../../genesis/budgets.md)

The recorded profiles use Chromium 156.0.8078.79 on shared x86-64 Linux with a four-CPU quota, each in a new on-disk profile. The processing order and overlapping loads vary. The first controlled input is the published baseline at `af33b6b`. The worker proxy has no production route. Only the IndexedDB client and the necessary service worker are shipped by the headless web lane.

## What each profile establishes

The driver validates the [portable input hashes](../closure-browser.md#reproduction), then installs a service worker with an asset digest list, stops the server and restarts a persistent browser offline three times. The first page has 50 items and the expected open total. Tests require distinct next-page results, the done filter, prior history, the preceding priority and revision, unique returned hits and exact totals of 1, 100 or 1,000, checked continuations, durable local edit receipts, readback, list visibility and appended history. Export through a fresh transactional file must end with the expected issue and history counts. A matching byte length across two exports does not establish byte equality. Three new edits produce 303 and 300,003 history entries on S and L. M has another 210 edits for a total of 30,213.

* `idbs/sqls2`, `idbm/sqm` and `idbL/sqlL` used the identical baseline Rust binary `01875565…` on both engines. Initial SQL parameter binding failed before measurement. Omitting empty binding arrays corrected it. The pilot SQL arm compared actual count to trigger metadata. A direct DELETE can lower both, so it could miss unrelated loss. Retain these cost observations separately from integrity evidence.
* `xS/xI/xL` added an independent catalog count and byte length and a second warm get. The first S control used the same failure code in setup and verification. These records also mixed Node and page clocks for navigation, so their navigation numbers are discarded. `bS/bI/bM/sM` use the final comparison driver on the same baseline. `sqlS/idbS` repeat contention and recovery with Rust `39f8b44b…`. `v6M/v6S` use the revised public client. File hashes in each observation identify the assets. Full profiles preserve all adverse runs, boot conditions, raw timestamps and memory samples.
* On S the worker returned a deliberate transaction failure, then SQLite error 13 under a temporary maximum page count after staging writes. Killing the worker before commit left no receipt after offline restart. The revised trial requires a successful single-row deletion followed by a specific catalog mismatch and rollback. Its separate full native migration test reaches 1, 2, 3, 4, checks the schema hash, index plan and integrity and observes the expected JSON failure. SQLite's competing tab was busy. IndexedDB aborted a real transaction and handled an injected QuotaExceededError at registry write. Two simultaneous updates produced one stale result. Both arms reopened a committed receipt and replayed its exact intent without a second edit. No proof of power-loss behavior, origin eviction or Safari support follows.
* The test source is about 31 kB across three disposable modules. The SQL portion alone is 13,297 source bytes for one workspace and a subset of commands. It cannot replace the broader browser contract. No downloaded SQLite executable, license payload, new product dependency or second production adapter enters Git.

## Times in milliseconds

One online setup elapsed time, then medians of three independent cold returns in the same profile. Navigation starts on the page clock and includes the catalog and first validated list, with no rendered frame. First measures just that request. Search includes continuing to 50 matches or proven exhaustion. Count includes every window, up to 391. A missing measurement is marked with a dash.

| Trial | Online | Navigation | First | Get | Same get | Page 2 | Done | History | Search | Count | First edit |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| idbs · v5 S | 511.8 | — | 253 | 50.9 | — | 26.1 | 29.5 | 17.3 | 18.9 | 52.6 | 93.3 |
| sqls2 · SQL S | 947.4 | — | 253.8 | 18.1 | — | 23 | 14.6 | 10.6 | 24.6 | 5.9 | 74.1 |
| idbm · v5 M | 290.8 | — | 368 | 13.8 | — | 17.3 | 23.5 | 8.7 | 447.5 | 359.7 | 30.9 |
| sqm · SQL M | 599.0 | — | 294.4 | 4.4 | — | 7.9 | 9.7 | 3.9 | 309.3 | 122.1 | 48.6 |
| sqlL · SQL L | 729.2 | — | 3519.1 | 20.3 | — | 15.1 | 26 | 6.5 | 1993.1 | 1024.5 | 45.8 |
| idbL · v5 L | 438.8 | — | 4431.7 | 125.2 | — | 283.2 | 153.9 | 96.5 | 177625 | 137528.4 | 442.8 |
| xS · SQL S | 1174.8 | — | 148.4 | 8.2 | 3.7 | 12 | 7.7 | 6.7 | 3.8 | 3.3 | 42.4 |
| xI · v5 S | 295.4 | — | 159.8 | 35.1 | 7.3 | 23 | 33.3 | 11 | 18.6 | 18.9 | 69.3 |
| xL · SQL L | 567.7 | — | 17771.4 | 34.6 | 16.2 | 109.5 | 150.5 | 70.8 | 10092.1 | 5542.1 | 388.5 |
| bS · SQL S | 2047.7 | 2928.8 | 527.9 | 98 | 17.7 | 81.6 | 49.6 | 37.7 | 14.6 | 9.9 | 132.3 |
| bI · v5 S | 1098.3 | 1620.4 | 493.9 | 87.4 | 39 | 81 | 84 | 22.7 | 58.1 | 43.5 | 260.2 |
| bM · v5 M | 1311.2 | 3582.1 | 2259.5 | 72.4 | 67.7 | 116.9 | 140.6 | 78.2 | 2592.4 | 2128.3 | 130.7 |
| sM · SQL M | 1176.0 | 2236.7 | 1079.2 | 16.1 | 5.2 | 19.6 | 31.1 | 9 | 628.1 | 255.8 | 124.8 |
| v6M · v6 M | 474.3 | 3143.7 | 1703.1 | 134.6 | 55.4 | 81.8 | 82.2 | 41.7 | 2323.7 | 1216.6 | 61 |
| v6S · v6 S | 234.4 | 611.1 | 137.2 | 19.6 | 11.3 | 19.9 | 17 | 18 | 18.3 | 11.5 | 38.3 |
| sqlS · SQL S | 1729.6 | 2202.4 | 401.3 | 29.5 | 13.2 | 52.1 | 24 | 9.9 | 9.1 | 9.2 | 126.2 |
| idbS · v6 S | 459.6 | 1288.9 | 393.8 | 72.8 | 24.2 | 46.2 | 81.4 | 59.3 | 63 | 50 | 183.5 |

## Storage and memory

Stage is file preparation. Import and export use wall milliseconds. Data uses the IndexedDB subtree on exit or OPFS file lengths before export. They have different accounting boundaries. The OPFS subtree after exit includes the export and sometimes the separate migration trial. Origin estimates are unreliable for open pooled handles. For example `xL` reports far less usage than the actual database pages. Neither storage figure establishes total installed footprint.

Blank is median browser-tree PSS in MiB. Active is the largest sampled delta after import through interaction. Peak covers the whole run including import, export and recovery against the same baseline. Samples include descendant processes of the Node launcher and exclude Node. Approximate 100 ms polling plus sampling overhead cannot give an exact OS high-water mark. Simultaneous browsers can change shared-page charges. No manual garbage collection, hidden warm-up reset or favorable outlier selection.

| Trial | Stage ms | Import ms | Export ms | Data bytes | Output bytes | Blank MiB | Active MiB | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| idbs · v5 S | 63.9 | 480 | 480 | 283954 | 270697 | 216.97 | 90.19 | 90.19 |
| sqls2 · SQL S | 38.2 | 508 | 324 | — | 270697 | 220.0 | 104.1 | 151.99 |
| idbm · v5 M | 6.1 | 3640 | 5054 | 10959632 | 26958751 | 281.2 | 193.34 | 193.34 |
| sqm · SQL M | 42.0 | 4046 | 6488 | 30040064 | 26958751 | 281.23 | 145.95 | 181.23 |
| sqlL · SQL L | 34.5 | 74179 | 50144 | 296476672 | 269356873 | 278.88 | 195.38 | 351.89 |
| idbL · v5 L | 30.7 | 58939 | 112603 | 27875915 | 269356873 | 274.3 | 171.0 | 206.11 |
| xS · SQL S | 106.9 | 340 | 290 | 368640 | 270697 | 211.07 | 75.09 | 103.01 |
| xI · v5 S | 18.5 | 441 | 317 | 283912 | 270697 | 217.22 | 55.76 | 86.9 |
| xL · SQL L | 57.6 | 183539 | 249100 | 296484864 | 269356873 | 210.55 | 163.26 | 269.95 |
| bS · SQL S | 228.6 | 964 | 1210 | 368640 | 270697 | 192.98 | 97.17 | 115.58 |
| bI · v5 S | 170.7 | 903 | 582 | 283931 | 270697 | 176.53 | 75.67 | 107.1 |
| bM · v5 M | 65.9 | 24859 | 11743 | 10954169 | 26958751 | 179.31 | 152.71 | 169.76 |
| sM · SQL M | 89.7 | 13676 | 10273 | 30048256 | 26958751 | 201.27 | 156.17 | 198.02 |
| v6M · v6 M | 64.2 | 11820 | 17902 | 10762909 | 26958751 | 215.45 | 176.05 | 176.05 |
| v6S · v6 S | 36.1 | 329 | 181 | 241853 | 270697 | 262.7 | 75.57 | 104.15 |
| sqlS · SQL S | 199.9 | 598 | 554 | 368640 | 270697 | 196.7 | 111.75 | 115.79 |
| idbS · v6 S | 105.0 | 903 | 393 | 241857 | 270697 | 198.68 | 71.29 | 90.57 |

## M distributions

Median / nearest-rank p95 / maximum / population SD in ms. Each column uses 200 retained calls after ten warm-ups on the third return. First edit uses the three post-restart observations. Measurements include response decoding and local commit. No visible-selection or rendered-receipt claim.

| Trial | Edit | Get | First 50 | First edit |
| --- | --- | --- | --- | --- |
| idbm · v5 M | 15.65 / 39.40 / 100.00 / 11.69 | 5.40 / 14.20 / 98.00 / 7.89 | 13.15 / 26.90 / 125.00 / 10.32 | 30.90 / 33.90 / 33.90 / 1.55 |
| sqm · SQL M | 11.50 / 19.70 / 58.30 / 5.50 | 1.60 / 4.90 / 25.10 / 2.20 | 6.70 / 11.10 / 15.70 / 2.20 | 48.60 / 51.30 / 51.30 / 6.48 |
| bM · v5 M | 47.10 / 112.20 / 232.10 / 30.33 | 17.30 / 47.00 / 108.40 / 15.03 | 36.15 / 106.30 / 366.80 / 36.43 | 130.70 / 207.40 / 207.40 / 36.71 |
| sM · SQL M | 33.95 / 58.20 / 149.20 / 15.15 | 4.60 / 11.50 / 20.80 / 3.25 | 16.70 / 27.20 / 52.80 / 6.81 | 124.80 / 131.00 / 131.00 / 18.46 |
| v6M · v6 M | 78.35 / 253.60 / 623.20 / 81.04 | 27.85 / 100.40 / 384.00 / 45.93 | 66.90 / 185.50 / 353.60 / 54.86 | 61.00 / 72.10 / 72.10 / 6.45 |

SQL had lower warm latency in these baseline comparisons, particularly for a complete rare count. A strict first edit often exceeded 30 ms on either engine. Large-issue searches were especially costly on IndexedDB. Each sparse continuation can cross the whole physical cardinality check plus packed lookups for actual candidates. The complete count uses a different window size and order. These numbers preclude claiming either engine passes. The later overloaded series showed much worse tails even on unchanged code. The v6 results here include a serious regression during contention. The [serial trial](serial-browser.md) kept v5, v6 and SQL browser launches separate and includes the remaining L results.

## What changed in the retained path

In v5 each addressed image key stored its shard and digest. The same digest also occupied a second store. A cold open or warm edit now uses one ordered bounded key request in place of three manifest requests. A new index writes 64 fewer records. A changed image saves one mirror write. The header still commits the ordered digest list to the workspace, generation and head. A cold return verifies every image. A write verifies the full list and every replaced image. Older dual representations must agree before conversion. Failed transitions preserve the old representation. Verified primary export and explicit rebuild remain available for recovery. Version 6 fences older writers. Do not downgrade a live origin by clearing it.

A planned edit carries the lengths of checked rows only within that transaction. A verified base miss contributes zero physical bytes to a sparse replacement. Unseen rows still use a checked lookup. No row body, permission, count or receipt is trusted across generations. The [browser test](../../../apps/web/test/browser.test.ts) observes one read of the edited primary row and one dirty image, no unrelated image fetch, no duplicate digest table, and rejection on old address damage. It aborts after a successful v1, v2 or legacy mirror request. Review found that omitting an IDB key in the original abort hook could itself throw before interruption. The new hooks forward keys and require the interruption. A cached-return test initially opened v6 as a future version and failed. It now creates v7 and checks v6 refusal.
