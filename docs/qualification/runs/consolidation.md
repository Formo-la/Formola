# Consolidation verification

Compare `f1b53bd` and [PR 21](https://github.com/Formo-la/Formola/pull/21) at `614aa0f` against the integrated tree on `interface/architectural-consolidation`. PR 21 changed native code and documentation. Use its [Mac pictures](https://github.com/Formo-la/Formola/actions/runs/50743716140) as the visual base. The [tracker](../resume.md) records ownership, interruptions and recovery. [Decision 35](../../genesis/research/browser-database.md) stands. No new storage, dependencies, schema version, CI jobs or threshold changes.

## Review findings and controls

* An independent clean-checkout review verified the pin and challenged real failures after integration. With 100 nonmatches before a match the first page can be empty. List and board share a five-window bound and offer continuation. Each append renews the on-screen trigger even if a sparse result still fits. Repeated notices initially erased a completed text count. Preserve it for the identical query and sequence, abandon superseded counts between windows, and invalidate menu counts on accepted sequence or catalog change. The menu cannot rely on a feed item after a reload has advanced its cursor. A canceled fixture verifies a layout change and save retain preset Show Done. A second review found that the first pick should replace that inherited filter. A five-value set loaded from storage still accepts additions.
* [Rust](../../../crates/formola-core/src/read.rs) ranks the requested siblings once on sparse plans. Indexed hosts supply live child witnesses for selected rows. No grandchild bodies or per-item IPC with matching helpers. Keep the bounded old-helper path. Compare the complete-state oracle, SQLite, checked browser directory and reopened plans. Ordinary summaries carry attached parent keys. Trusted creation suggestions use explicit choices only. Keep [restricted callers](../handoff.md#disabled-boundaries) on their original projections.
* [Directory tests](../../../crates/formola-web/src/directory.rs) check one direct and one nested posting visit on the small plan fixture. An exact compound reuse avoids six partition probes. Direct, SQLite and offline tests require the engine to supply creation suggestions. A changed role or insufficient contrast must fail [the existing gate](../../../tools/check.py). Native inputs, commands, motion and accessibility remain native. Only Mac consumes the design data today.
* [Reproduction](views.md#reproduce) gives the toolchains, locked targets and corpus commands. Run `cargo fmt --all --check` and Clippy with those five test packages and `--all-targets -- -D warnings`. Run the graph, audit, machine schema, lane and headless checks there, `python3 tests/qualification.py`, `python3 tests/stress.py --debug` and `python3 tests/native.py`. Run `cargo test --locked -p formola-web directory::cost::query_cost -- --ignored --nocapture` separately. Use a scratch volume with the required reserve. An initial stress run stopped for disk reserve. Moving only temporary build cache aside allowed eight clients and 29 checked receipts. The cache was restored.
* The baseline passed 68 Swift tests, the combined PR 21 tree 71 and the corrected tree 74. Three more runs of the late-match, personal edit and menu cases passed. The five Rust packages passed 141 tests including doctests plus the separate ignored index exercise. Browser checks passed before and after with 21 tests. Type checks, Effect diagnostics, negative controls and raster ran on the revised package. The audited minimal graphs remain 27/15/49/55 (core/protocol/store/CLI), 270 locked archives and 512 lane sets. See the PR for Mac render comparisons, integrated CI and merge evidence.

## Browser measurements

Use the file invocation in [the view checks](views.md#reproduce), 10,000 issues, synthetic archive SHA-256 starting `da33ed55e6`, Linux Chrome 156.0.8078.79. Each row uses a fresh profile, three offline restarts, 210 iterations with ten warmups discarded for nearest-rank percentiles, zero origin requests, 40 count windows and an export of 10,000 issues and 30,213 history entries. Times in ms.

| Build | Compound first / median / p95 | Edit / get / existing list p95 | First request | Offline navigation |
| --- | --- | --- | --- | --- |
| Base | 127.6 / 21.3 / 49.7 | 64.6 / 23.2 / 39.3 | 711, 751, 503 | 1270, 1333, 1188 |
| Intermediate, competing load | 71.7 / 21.9 / 79.6 | 83.0 / 34.7 / 44.9 | 955, 1130, 1012 | 1835, 1963, 2839 |
| Combined | 60.7 / 15.3 / 27.3 | 42.5 / 21.5 / 31.3 | 612, 710, 463 | 1719, 1120, 855 |
| Repeat | 59.4 / 16.9 / 36.6 | 51.9 / 17.3 / 33.1 | 667, 659, 936 | 1796, 1073, 1889 |

Local feedback costs on this shared machine varied. CLI incremental 18.0 to 18.6 s, release web build 58.7 to 85.6 s, browser test command 59.1 to 108.7 s. The combined build and tests overlapped local compilation. Treat these as observations only. Use the integrated workflow timeline for CI. Wasm changed from 892,254 raw / 285,245 gzip to 892,172 / 286,384. Sharing page rendering recovered an intermediate overrun and leaves only 336 gzip bytes under the original cap. Inspect size before adding exports.

Both combined traces still exceed 20 ms compound p95 and 600 ms offline navigation. Edit, get and existing list tails also miss the reference targets. Keep [PERF-02, 05 and 06](../../genesis/budgets.md) with systems, build and integration owners. Reproduce on reference hosts and isolate startup, verification and transaction time before considering more changes. These trials do not establish causality or release qualification. No integrity checks, limits or gates were relaxed.

## Published comparison

[Main at 4d88f5d](https://github.com/Formo-la/Formola/commit/4d88f5df204fe82888e24cdb41c777404f43009d) has both reviewed parents and the exact [PR 22 tree and visual evidence](https://github.com/Formo-la/Formola/pull/22#issuecomment-7904805154). Of 62 matched Mac frames, 59 were pixel-identical to PR 21. Assignee and delete previews permuted sample entries. The command panel showed loaded results, identical to PR 20. No still substantiates assistive technology or motion.

[Systems 83](https://github.com/Formo-la/Formola/actions/runs/50750537857) had four cache hits, 23 s to contracts, 344 s elapsed from first start and 954 runner-seconds. [Systems 81](https://github.com/Formo-la/Formola/actions/runs/50744502799) took 26, 361 and 909 s respectively. Mac grew from 226 to 308 s, web fell from 203 to 179 s. Use repeated runs to separate runner variance from compiler cost. Ten receipts in four digest-checked archives replayed against the commit and nine-lane plan. Sampled command tree peak was 2,417,926,144 bytes. [Build 39](https://github.com/Formo-la/Formola/actions/runs/50750537802/artifacts/17415653346) passed both development hosts and download, inner checksum, plist, arm64, helper and views contract checks.

The follow-up [native profile check](../interface.md#profile-path-consistency) passed 75 tests via `python3 tests/native.py` on Linux. Confirm the Darwin alias on the Mac lane and compare window journeys against PR 22. No signing or data-format change.

## After accounts and sync

Compare `971f936` with [PR 31](https://github.com/Formo-la/Formola/pull/31). The [journey replay](../account-journeys.md) covers admission, recovery and interruption. See the [interface handoff](../interface.md#recovery-after-pr-29) for ownership. No dependency, acceptance threshold, public CLI or query change.

* Native recovery used to read and settle a durable edit separately. The installed store now reconciles the current entry under one reserved transaction and one lease. Typing, selection, input methods and the unsent buffer remain native. Keep the existing explicit settle path for an outstanding operation. The engine owns the durable result. In an isolated test copy, giving stale, refusal and review the same displayed wording still passed five sending cases including lost answers. Shipping text was unchanged by that experiment.
* The model mirrored pause and a one-shot grant. Use worker status and the active run. Retain `SyncGlance` as a projection, `SyncRun` for one interaction and the native monotonic wakeup coalescer under decision 60. The same trigger vectors exercise both hosts. Crossing a process boundary for every timer event would add work. Recovery setup already read the exact saved file back. Retain that check, explicit safe-storage confirmation and the separate live verification route.
* Linux, Rust 1.100.1, `CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -p formola-cli`, two binaries in ABBA order with fresh homes. Start `serve --stdio --device-v1` on one local issue titled Test. In each iteration store title Edit, submit on close under a new operation id but send no issue update. Time [read then settle versus resume](../drafts.md), verify the pending operation cleared and Edit survived. Use 32-character frame ids, newline JSON, ten warmups and 100 observations per run. Across 200 per path, two round trips and 1,310 bytes became one and 498 bytes. Median / nearest-rank p95 went from 19.714 / 52.481 to 14.292 / 27.594 ms. Concurrent builds make elapsed times descriptive. Frame and byte reductions held for every observation.
* The three affected local Rust suites passed 165 tests. Sync passed its 45 default unit cases plus explicit delayed, withdrawal and hosted checks. Run ignored cases through [the existing lanes](../../../tools/lane.py). The account service passed six tests and the browser passed 23. The isolated raster fixture produced 2,055 bytes with SHA-256 prefix `ec4616c4b6e4`. Release Wasm changed from 855,268 / 283,480 raw / gzip bytes to 855,361 / 283,329. The original gzip cap is 286,720 bytes. Client and worker raw sizes stayed at 174,682 and 58,577. Local release build commands took 204 and 98 seconds with different caches and load. These are not comparable clean builds.

### Browser control after PR 29

Repeat [the staged file run](views.md#reproduce) with the same frozen 10,000 issue corpus, Chrome 156.0.8078.79, fresh `CAPACITY_TEMP_PROFILE` per invocation and three offline restarts each. Verify asset hashes against that side's built package. An early attempt mixed a regenerated client with the previous integrity manifest. Discard that packaging error and regenerate each package from its own inputs. All reported runs exported 10,000 issues and 30,213 history entries and made zero origin requests offline.

Baseline → revised medians in ms. List and edit here are single operations per restart, not tail estimates.

| Order | Offline navigation | First list | Next list | Edit | Count across 40 pages |
| --- | --- | --- | --- | --- | --- |
| AB during builds | 4080.9 → 2250.5 | 2143.6 → 1351.4 | 64.5 → 94.8 | 136.0 → 93.8 | 1319.6 → 1394.6 |
| ABBA | 1305.9 → 1581.2 | 695.4 → 851.5 | 28.8 → 31.4 | 57.2 → 56.5 | 690.0 → 789.6 |
| BAAB | 1360.5 → 1226.4 | 753.8 → 704.9 | 42.6 → 41.6 | 55.6 → 56.8 | 722.4 → 625.1 |
| Both orders, 12 restarts each | 1331.4 → 1331.5 | 695.4 → 810.6 | 40.4 → 37.7 | 56.3 → 56.5 | 713.4 → 708.7 |

The first list was slower overall, with direction reversed between the two orders. Export took 16.7 → 35.8 seconds during builds and 6.1–6.5 → 6.0–7.0 across both later orders. These runs do not isolate a code effect. Browser storage and query paths did not change. The shared Rust edit separated draft history. Retain the existing PERF-02 hold with systems and integration owners. Both builds exceed the 600 ms offline and 20 ms page targets on this host.
