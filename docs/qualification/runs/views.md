# View checks

Compare [decision 49](../../genesis/views.md) with [the host contract](../handoff.md#saved-views-integration) from `b211b7f` through `8588363`, packed reads in `258d6cc` and final count reuse after `f96d1e0`. Use synthetic data and disposable private paths. These Linux cloud trials exercise regression controls. They cannot establish [reference device or release budgets](../../genesis/budgets.md).

## Reproduce

From the repository root with the locked toolchains and dependencies in place, run the following. Use the [native host setup](../../../tests/native.py) for the Swift and helper checks. Use a writable memory filesystem only for the indicated SQLite read experiment. Run timing commands serially.

```sh
python3 tools/check.py --graph
python3 tools/audit.py --graph
python3 tools/ci_test.py
python3 contracts/machine/v1/check.py
cargo test --locked -p formola-core -p formola-protocol -p formola-store -p formola-cli -p formola-web
cargo build --locked -p formola-cli -p formola-store --bin formola --example independent --example store_perf
python3 tests/headless.py
cargo build --locked -p formola-sync -p formola-self-host
python3 tests/native.py
export TEST_SYNC_WORKER="${CARGO_TARGET_DIR:-target}/debug/formola-sync"
export TEST_SYNC_RELAY="${CARGO_TARGET_DIR:-target}/debug/formola-self-host"
export FORMOLA_SELF_HOST="$TEST_SYNC_RELAY"
cargo test --locked -p formola-sync -- --include-ignored
cargo build --locked --release -p formola-store --example store_perf
TMPDIR=/dev/shm "${CARGO_TARGET_DIR:-target}/release/examples/store_perf" M
cargo test --locked --release -p formola-web query_cost -- --ignored --nocapture
ISSUES=100000 cargo test --locked --release -p formola-web query_cost -- --ignored --nocapture
fixture=$(mktemp)
cargo run --locked --release -p formola-core --example corpus -- 10000 archive > "$fixture"
cd apps/web
npm run build && npm run check:source && npm run test:built && node test/raster.mjs
python3 tools/capacity.py "$fixture" 10000 --file --profile
CAPACITY_TEMP_PROFILE=$(mktemp -d) node test/capacity.mjs "$fixture" 10000 archive file
```

* [Frozen inputs](../../../contracts/local/v2/view-pages.json) exercise page, cursor, order, search and count equivalence against complete State. [SQLite](../../../crates/formola-store/tests/views.rs) adds hand-calculated expectations, stale revisions across connections, private export exclusion, invalid requests, storage damage and limits. [Replica checks](../../../crates/formola-store/tests/replica.rs) exercise the owner boundary, reader-relative assignment, replay and checkpoint adoption.
* [Browser checks](../../../apps/web/test/browser.test.ts) cover offline reopen and retries, a replacement over a packed base, compaction with more than 64 edits, and corruption. [The CLI driver](../../../tests/headless.py) exercises JSON commands. Issue-scoped grants remain closed to workspace queries.
* M uses seed 41. Intersect Todo or Review or high or urgent with exclusion of label four, group by priority and sort within it by status and descending key. The native and browser generators spell this label `label-04` and `label4` respectively. Require 7,500 matches, a 50-item page and in Chromium the newly edited issue first. Discard ten warmups and take nearest-rank p95 over 200 calls. Check the first request separately. A warm page still loads and verifies its selected issue rows.

## Evidence

The `258d6cc` Chromium 156.0.8078.79 file run used an initially clean, nonpersistent storage grant and a 1280 × 800 viewport. Input SHA-256 `da33ed55e6ef6c065564146bc95118eabf84b35843721b3726a6f8468897de33`. Three offline restarts, zero origin requests, 40 text count windows on the final restart, 10,000 issues and 30,213 history entries on export. The process tree sampler measured a 145.14 MiB maximum delta from blank and 126.03 MiB during the last active interval. The `36e9464` package (Wasm SHA-256 `0bc95d1effa5e9537ff95a12118a1a1f3dd3d244370a563bacfe34702a987c86`) repeated those integrity and offline checks. Peak sampled delta was 157.98 MiB. Those samples cannot rule out shorter spikes.

* The first SQLite plan recounted and sorted all matches for every page. Resolve categorical prefixes once, reuse up to 30 bucket sizes under the cursor scope and read through existing indexes. Three requested rows without ancestors cost three issue payloads, and counting reads none. See [the structural check](../../../crates/formola-store/src/tests.rs).
* The browser reads a checked base and any edits in one transaction. Profiling showed 50 separate overlay lookups even on a fresh import. Fetch up to 65 overlay keys in the same transaction. A complete set of at most 64 can prove absence. Larger sets use point reads. Verify each selected row against the Rust directory and preserve plan order, including when the last read completes first. The automated 130-issue fixture checks one overlay read for one modified issue on a page of 50. Neither approach caches decoded pages.
* Wasm gzip fell from 286,303 to 284,635 bytes. The test build's client and worker are 55,549 and 20,855 gzip bytes. The browser uses one size profile, validates the archive envelope explicitly and shares its typed storage decoder for individual archive values. Binaryen Oz and forcing the LLVM inline threshold to zero both grew the module and were rejected.
* Rust 1.100.1 on four shared vCPUs. Compare `b211b7f` and `8588363` with separate empty tmpfs targets, locked cached dependencies, `CARGO_INCREMENTAL=1 CARGO_BUILD_JOBS=3 CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -p formola-core --message-format=json`. In disposable checkouts change only the default limit in `State::pagination` from 50 through 51–55. Alternate the two checkout orders. One clean build each took 31.438 and 29.630 seconds. Median of five unchanged runs took 0.166 and 0.139 seconds, rebuilding zero units. Median of five edits took 2.202 and 2.179 seconds, rebuilding just the core. Both clean and edit times exceed the reference targets on this host. No lockfile, build graph or workflow additions. This comparison does not certify hosted CI.

### Measured page costs

The SQLite run on `258d6cc` returned 7,500 matches. From the release adapter on tmpfs the first compound page took 9.220 ms, median 1.884 ms and p95 3.964 ms. An earlier run on `8588363` gave 2.855 ms p95. These results exclude durable storage latency. The packaged x86_64 Linux CLI measured 4,476,968 bytes, 2,107,681 compressed and 6,646,157 installed. A separate disposable sweep compared 1,280 complete SQLite replies against State, using three grouping modes, every ordered pair of distinct sort fields in both directions, nullable assignment and label predicates, hidden groups and seven-row pages. All agreed.

Browser round trips in milliseconds on the same Linux host. Use the file command above in each checkout, with a fresh profile and the matching assets per build. The old driver has no compound query. The Chromium pair ran back to back without PSS sampling. The other runs show host variability.

| Build and run | Existing list median / p95 | Compound first | Compound median / p95 |
| --- | ---: | ---: | ---: |
| `b211b7f` paired | 17.75 / 29.2 | unavailable | unavailable |
| `258d6cc` paired | 16.5 / 27.9 | 44.4 | 14.1 / 33.1 |
| `258d6cc` earlier standalone | 16.6 / 28.2 | 51.9 | 15.15 / 42.3 |
| `258d6cc` with PSS sampling | 16.5 / 36.3 | 62.4 | 17.2 / 44.5 |
| `36e9464` with PSS sampling | 17.65 / 33.6 | 65.2 | 17.75 / 32.7 |

The 20 ms filtered page p95 target remains open. All three `36e9464` offline first-page requests also exceeded 600 ms (856, 647 and 677 ms). The paired trial's existing get and edit p95 were 14.9 and 38 ms on main and 15.6 and 36.2 ms on the branch. Do not claim full PERF-02, infer a statistically significant change from one pair or remove the transaction and integrity checks to meet a latency target. System owners retain browser performance qualification on the reference devices, separately from the creative handoff. If the reference run confirms the excess, trace IDB range count, base reads and post-transaction delivery separately from directory selection. Keep physical row accounting and digest checks intact.


### Count reuse

The [directory test](../../../crates/formola-web/src/directory.rs) caught a repeated full walk on count after list. It now requires zero visits and zero payloads for repeat totals and count after list. At `36e9464` a count without a list held six status counters. The refinement below adds five priority counters. The next list must still establish order. Any text predicate still requires the checked text path.

The [release probe](../../../crates/formola-web/src/directory/cost.rs) runs the browser directory on the host with its own projected fixture. Warm compound-count median and p95 after list were 8.161 and 8.865 microseconds for 10,000 issues and 8.131 and 8.979 microseconds for 100,000. This isolates Rust planning and excludes actual browser transport, full record reads and rendering. Use the visit assertions for regression control. The probe ran alongside other work.

### Integration on main

Through `f44a1f1`, [PR 18](https://github.com/Formo-la/Formola/pull/18) kept the native controls, model, decision 48, v2 base schema, dependency locks and workflows from `b1d2d1e`. The Mac adapter negotiates the extension. The subsequent refinement adds an optional totals field to the model. Require the views schema and operation before extended calls. A new helper test saves, closes, reopens, checks the receipt and compares list and count. Separate peers omit the extension or supply an unknown digest. Both retain the original list. The first local run started before these fixtures were installed. A fresh run passed all 59 Linux Swift tests. The five Rust packages above passed 140 tests. Keep [the interface contract](../handoff.md#saved-views-integration) with the matching build.

The browser directory compares each canonical UUID by its unsigned value. Rust checks the original spelling, version and variant and keeps the text for payload lookup. No order or on-disk representation changes. An exploratory Node Wasm probe timed ten fresh loads of 64 synthetic shards with 10,000 projections, including root creation, per process. Excluding each first load, medians were 119 and 144 ms before, 95 and 94 ms after. Linear memory after the loops increased from 10,158,080 to 10,551,296 bytes. This isolates repeated construction in a warmed runtime. It cannot predict cold navigation.

For a complete sparse overlay the browser can queue the first packed base read alongside edits. Wait for both before delivering any group to Rust. The browser test checks request order, one exact lookup and a full page with the edit first. Preserve the dense fallback, physical row count, digest checks and transaction boundary.

To repeat the file comparison, run the command above at `36e9464` and `8065b3d` in the order below. For the intermediate build in a disposable checkout of `8065b3d` restore only `apps/web/src/worker.ts` from `36e9464` before building to isolate the first two changes. Restore the matching worker for the final trials. Each run used a new profile, the same Chromium version and the same archive as above. The offline column measures navigation through the first 50 rows, including adapter setup, on three separate restarts. The request alone excludes navigation and setup. All times in ms.

| Build | Compound median / p95 | Edit / get / existing list p95 | Offline first request | Offline navigation |
| --- | ---: | ---: | --- | --- |
| `36e9464` | 13.0 / 32.9 | 30.3 / 13.3 / 20.7 | 459, 496, 421 | 1093, 888, 642 |
| Numeric comparison and overlapping reads | 12.1 / 21.0 | 34.6 / 15.0 / 24.0 | 1177, 556, 559 | 2178, 1232, 888 |
| Same, repeated | 11.3 / 23.3 | 27.6 / 13.9 / 25.1 | 626, 672, 439 | 1016, 1217, 805 |
| `36e9464` | 13.0 / 23.0 | 30.2 / 12.7 / 23.8 | 700, 527, 651 | 1079, 877, 999 |

The paired runs show variable tail latency and slower offline navigation in the modified build. A separate standalone run on that build reached 43.6 ms compound p95. With sampling it reached 38.6 ms and a peak delta of 165.53 MiB. Preserve these unfavorable results when comparing later builds.

The integration build `8065b3d` also replaces opening a Cache and then matching each asset with one generation-specific lookup. Eviction returns 503 without recreating the cache or serving another generation. All 21 browser package tests passed, including damaged updates, offline reopen, cancellation and eviction. Test gzip sizes in bytes were 284,859 Wasm, 55,560 client and 20,848 worker. Wasm SHA-256 `a66997e3103557604235fb83ac5197d93c434c50d58b97dae065211aa1ae51c9`. The worker change leaves the Wasm digest unchanged.

| `8065b3d` | Compound first / median / p95 | Edit / get / existing list p95 | Offline first request | Offline navigation |
| --- | ---: | ---: | --- | --- |
| Standalone | 55.7 / 14.05 / 28.2 | 44.6 / 20.2 / 36.1 | 686, 474, 597 | 1018, 906, 1252 |
| With PSS sampling | 53.7 / 15.1 / 38.6 | 44.0 / 19.2 / 38.9 | 604, 486, 430 | 1128, 963, 1007 |

Both final runs completed three offline restarts with no origin requests, 40 count windows on the last restart and an export of 10,000 issues and 30,213 history entries. Peak sampled process tree delta was 163.94 MiB. The smaller number of lookups and faster isolated directory builds did not reliably translate into a faster launch. PERF-02 stays open against 20 ms filtered, 5 ms get, 30 ms edit and 600 ms offline. Measure again on the reference browsers, separate page navigation and client setup from directory verification and IDB work, and retain every storage check. PERF-05 and release qualification remain open.

### Pre-merge refinement

Compare `f44a1f1` with `24babc2`. [Decision 49](../../genesis/views.md#group-boundaries) keeps status, priority and flat lists. The review found priority headers could only use status totals or the loaded slice. The core now projects five priority counters for that grouping alongside the six status counters. The same bounded totals travel with text continuations. No persisted data changed.

* RS-01 and SE-08. Indexed hosts inspect the validated selection through read-only methods. The intermediate plan stays private. Facets and ranks are borrowed comparison inputs. A host cannot install an expression or order by assigning public fields. Out-of-tree indexed hosts must replace direct selection field access with methods and use `query::Totals` in windows and count hints. The normal [embedding calls](../handoff.md#direct-rust-use) retain their signatures. Run `cargo run --locked -p formola-core --example embedded`. The SQLite integration test exercises both page iterators including an invalid limit and terminal error.
* SE-10. SQLite reuses its bounded status and priority distribution. An exact text hit reads priority from the same projection. No extra issue hydration or SQL compiler. The browser accumulates the fixed totals while selecting and sorts one vector of shared references in place. Priority and cycle join the existing ordering keys. A sort without a residual expression skips the second lookup of each projection. The structural test checks zero candidate visits for a plain priority count and warm compound count reuse.
* [Cross-host inputs](../../../contracts/local/v2/view-pages.json) include both assigned and unassigned work, nested negation, missing and present parents and cycles, hidden groups, text and compound order with ties. An early parent fixture was rejected because placement requires a rank. The full 320-candidate text test needs exactly 64 visits after the first 256. The smaller cases retain their original 16-visit ceiling. Both indexed hosts compare complete replies and cursors with Rust. The hand-computed SQLite result and real offline browser and Swift checks also assert totals across pages.
* Validation passed 140 Rust, 60 Linux Swift and 21 web tests, Clippy, the embedding example, CLI, TypeScript, Effect, formatting, package and contract checks. The existing build graph, dependency locks, storage versions, native controls and budget definitions are unchanged.

QA-06 on the same Linux host. The test Wasm grew from 890,087 to 892,254 bytes, gzip 284,859 to 285,245 of 286,720. Revised SHA-256 `9adb3e5cb7946ca35181808c736a013f4898b7acd5164cf5d47024efae46443c`. Client and worker gzip sizes were 55,561 and 20,849 bytes. The integrated build took 62.91 s alongside native checks with warm dependencies. That is a release packaging sample, outside the controlled dev build comparison.

For each build run `node -e 'const b=require("fs").readFileSync("gen/formola_web_bg.wasm");const t=performance.now();new WebAssembly.Module(b);console.log(performance.now()-t)'` from `apps/web`. Five fresh Node 24.22.3 processes each in ABBA, ABBA, AB order gave 8.55, 5.28, 10.78, 5.62, 8.54 ms before and 6.47, 9.45, 10.78, 6.92, 5.78 after. This isolates V8 module construction with default lazy compilation. It excludes browser startup and later execution. The exploratory directory probe above ended at the same 10,551,296 linear memory bytes in both builds.

Run the file command in each checkout in sequence, then repeat with profiling on the revised build. The new harness additionally checks the sum of the five priority totals on every measured page. Times in ms.

| Build | Compound first / median / p95 | Edit / get / existing list p95 | Offline first request | Offline navigation |
| --- | ---: | ---: | --- | --- |
| `f44a1f1` | 41.1 / 12.1 / 24.0 | 34.3 / 14.2 / 23.4 | 483, 447, 717 | 796, 860, 1160 |
| `24babc2` | 37.4 / 11.8 / 20.4 | 37.4 / 15.5 / 26.4 | 534, 447, 655 | 917, 869, 1044 |
| `24babc2` with PSS sampling | 50.8 / 15.1 / 25.9 | 41.2 / 18.3 / 31.4 | 403, 453, 513 | 741, 780, 986 |

All three runs completed three offline restarts, zero origin requests, 40 count windows and an export of 10,000 issues and 30,213 history entries each. Peak sampled delta in the revised run was 159.34 MiB. The paired compound p95 improved by 3.6 ms but still missed 20 ms. Edit, get and existing list tails worsened in this pair. Navigation including setup remained above 600 ms even where the request alone was faster. The isolated module construction samples cannot explain that gap. No general speedup or release pass follows from these trials. Systems owns PERF-02 on reference hardware including Safari, with separate page startup, client initialization, index verification and transaction traces. The build owner retains PERF-05. These measurements confer no authority to drop integrity checks, change a budget or move query logic to a client.
