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

The `258d6cc` Chromium 156.0.8078.79 file run used an initially clean, nonpersistent storage grant and a 1280 × 800 viewport. Input SHA-256 `da33ed55e6ef6c065564146bc95118eabf84b35843721b3726a6f8468897de33`. Three offline restarts, zero origin requests, 40 text count windows on the final restart, 10,000 issues and 30,213 history entries on export. The process tree sampler measured a 145.14 MiB maximum delta from blank and 126.03 MiB during the last active interval. The final package (Wasm SHA-256 `0bc95d1effa5e9537ff95a12118a1a1f3dd3d244370a563bacfe34702a987c86`) repeated those integrity and offline checks. Peak sampled delta was 157.98 MiB. Those samples cannot rule out shorter spikes.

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
| Final count reuse with PSS sampling | 17.65 / 33.6 | 65.2 | 17.75 / 32.7 |

The 20 ms filtered page p95 target remains open. All three final offline first-page requests also exceeded 600 ms (856, 647 and 677 ms). The paired trial's existing get and edit p95 were 14.9 and 38 ms on main and 15.6 and 36.2 ms on the branch. Do not claim full PERF-02, infer a statistically significant change from one pair or remove the transaction and integrity checks to meet a latency target. System owners retain browser performance qualification on the reference devices, separately from the creative handoff. If the reference run confirms the excess, trace IDB range count, base reads and post-transaction delivery separately from directory selection. Keep physical row accounting and digest checks intact.


### Count reuse

The [directory test](../../../crates/formola-web/src/directory.rs) caught a repeated full walk on count after list. It now requires zero visits and zero payloads for repeat totals and count after list. A count without a list holds six integers for results. The next list must still establish order. Any text predicate still requires the checked text path.

The [release probe](../../../crates/formola-web/src/directory/cost.rs) runs the browser directory on the host with its own projected fixture. Warm compound-count median and p95 after list were 8.161 and 8.865 microseconds for 10,000 issues and 8.131 and 8.979 microseconds for 100,000. This isolates Rust planning and excludes actual browser transport, full record reads and rendering. Use the visit assertions for regression control. The probe ran alongside other work.
