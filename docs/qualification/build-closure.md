# Native compilation and CI

This record continues the [compiler investigation](builds.md) and [five development trials](continuation.md). The baseline is [5000037](https://github.com/Formo-la/Formola/commit/5000037b096b03ca8a44a9360123a2ec36c1a193) with the [Bible pin](../../governance/bible.lock). [PERF-01, PERF-05, PERF-06](../genesis/budgets.md), [RS-05](../../governance/snapshot/chapters/rust.md) and the existing independent consumer and security checks still apply.

## Locate the work

A fresh locked, offline two-job CLI check on x86-64 Linux 6.18.64 took 111.641 s elapsed and 153.729 s child CPU. This was an empty RAM-backed target on a shared four-CPU quota with 16 GiB, Rust 1.100.1 (20ddd0171), Cargo 1.100.1 (3acc79c0c), default profile, linker and bundled SQLite. The runs here are diagnostics on a busy host. The [sanitized samples](build-closure-samples.json) preserve the unit list and C trials. The previous four-job check median of 53.745 s and the 35 s ceiling remain the relevant comparison and threshold.

| Baseline Cargo unit | Start s | Duration s |
| --- | ---: | ---: |
| libsqlite3-sys build script execution | 43.67 | 47.79 |
| rustix metadata | 60.02 | 19.24 |
| syn | 10.11 | 11.61 |
| serde_derive | 30.31 | 11.37 |
| formola-core metadata | 96.43 | 10.17 |
| rusqlite metadata | 94.97 | 4.63 |
| formola-store metadata | 106.59 | 3.71 |
| formola-cli metadata | 110.31 | 1.19 |

Compilation overlaps. Cutting the whole duration of one unit would leave work on the other path. The [earlier four-job trace](continuation.md) likewise implicated the SQLite compilation and the core. A different final application linker cannot remove either dependency from a fresh check. The CLI uses rustix for ownership checks, file-system type and no-follow opens. Serde derives share one parser and one derive proc macro. Dropping them would put manual wire parsing into the authoritative engine.

The 76 fresh compiler artifacts included eight targets built both as host code and target metadata for the [schema and table check](../../crates/formola-protocol/build.rs). Keep its hashes and Cargo-only failure diagnostics. A name-and-version tree alone misses that duplication. The normal local debug build shares those hashing libraries. The [earlier host JSON duplication](builds.md) stays removed. The dependency closures including build edges remain 27 core, 15 protocol, 49 store and 55 minimal CLI packages.

## Compile the SQLite features in use

The pinned [libsqlite3-sys 0.41.0 build script](https://docs.rs/crate/libsqlite3-sys/0.41.0/source/build.rs) enables full-text, spatial and phonetic features by default. Neither the store schema nor the relay issues SQL using them. The [workspace Cargo config](../../.cargo/config.toml) uses its supported, rebuild-tracked LIBSQLITE3_FLAGS input to undefine only FTS3, FTS3 parentheses, FTS5, RTree and Soundex. The lock, amalgamation, Cargo profiles, debug information and warning policies are unchanged. Build workspace applications from the repository or a descendant. Cargo resolves project configuration from the invocation directory. External hosts embedding the store can retain their own compatible SQLite options.

The [store test](../../crates/formola-store/src/tests.rs) queries the actual connection with sqlite_compileoption_used. It requires API armor, default foreign keys, serialized threading, DBSTAT and STAT4, and checks absence of each unused option. It runs inside the existing unit binary. Search still uses the domain's terms and checked pages. No schema change, data rewrite or external SQLite installation is involved.

### Isolated C measurement

With verified Cargo downloads and a fresh target, run `CC_ENABLE_DEBUG_OUTPUT=1 cargo check --locked --offline -j 2 -p formola-cli --timings --message-format=json-render-diagnostics -vv` at the baseline. The cc build log shows the exact compiler invocation for sqlite3.c. Keep local paths private. In the same crate directory replay that invocation with a disposable output, then insert the five undefines before the output argument. Preserve all other arguments, including -O0, -g and frame pointers. These samples used Debian GCC 14.2.0-19, a low-priority compiler process, child user plus system CPU and monotonic elapsed time. GNU size reports the text column. Only the C compile is timed.

| Trial in execution order | Options | CPU s | Elapsed s | Object bytes | Text bytes |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | Original | 24.08 | 32.295 | 5,978,240 | 1,581,010 |
| 2 | Reduced | 22.46 | 31.761 | 4,330,304 | 1,169,671 |
| 3 | Reduced | 23.61 | 46.735 | 4,330,304 | 1,169,671 |
| 4 | Original | 35.86 | 192.270 | 5,978,240 | 1,581,010 |
| 5 | Original | 35.31 | 288.336 | 5,978,240 | 1,581,010 |
| 6 | Reduced | interrupted to return CPU to integration | — | — | — |

Object bytes fell 27.6% and text bytes 26.0%. Both complete pairs consumed less CPU after reduction. Changing contention prevents a reliable wall-clock estimate. A small C program linked to the reduced object verified all ten options independently. The checked-in test repeats the checks through SQL in Rust.

The local standalone release experiment was interrupted to return CPU to integration after the bundled release C object compiled. Its time to interruption was 1,234.582 s elapsed and 346.336 s child CPU. It supplies no executable size, build time or successful package claim. Use the release receipts from the integrated CI run for that product.

## Regression controls

* The [native lane](../../tools/lane.py) retains the independent example and real CLI in one build. The same build now supplies Cargo JSON while diagnostics still reach stderr. The [aggregate](../../tools/required.py) rejects missing data, more than 69 compiler artifacts for these two outputs, repeated targets, impossible rebuild counts and increases in the four Linux package closures. Review graph or feature changes explicitly. A Cargo artifact counts one package, target name and kind per emission. Running a build script takes time independently of compiling its executable.
* [Feedback](../../tools/feedback.py) extracts the pinned Cargo timing array as data, keeping only package name, phase, start and duration in seconds. [Cost review](../../tools/cost.py) flags newly duplicated check targets, unexpected artifact growth, any identical rebuild, more than one private-edit rebuild or more than two for the public protocol and consumer edit. Existing timing and memory limits remain. Use verified downloads with separate fresh check and build targets. Run `python3 tools/feedback.py --series 5 --jobs 4 --dev-only` on the reference host and repeat with two jobs on 8 GiB.
* Changes to the private replica worker, self-host or their wire contracts now include Mac. The native runner first builds the minimal CLI, then the optional worker and relay, and passes their paths to the Swift fixture. The ordinary Linux group still owns the full protocol and replication tests. The [workflow](../../.github/workflows/check.yml) binds the Cargo config to the download key. The aggregate binds it to each command receipt. No new runner, compiled cache, test skip or reduction in validation scope was introduced.
* The [controls](../../tools/ci_test.py) exercise all 512 logical lane sets with ordinary and scheduled plans and reject altered commands, missing worker environment, a duplicate compiler variant, graph growth and changed validation counts. The limits for the first CI result, hit, miss, full schedule and accumulated hit runner time remain 90 s, 480 s, 840 s, 2,400 s and strictly below 1,500 s respectively.

## Verification

The [integrated change](https://github.com/Formo-la/Formola/commit/5c60bbe935f6d988aa4d08e86157b6309c40e5ca) passed checks of the pin, links, dependency policy, the 270 cached crate archives, the graph receipt and the 512 lane selections. Actionlint accepted the workflow. A disposable empty-package control using the pinned Cargo verified that the timing reader reports no work on an identical check.

During integration, the shared debug target built the CLI and independent store example with 69 compiler artifacts, 43 rebuilt and no repeated targets. The aggregate accepted the actual compiler counts. The SQLite options unit test passed all ten checks. The [headless](../../tests/headless.py) and [qualification](../../tests/qualification.py) suites passed, including stale writes, lost results, recovery, backup, export, discussion and conflict choices. This was functional testing with one job, debug info disabled, lock waits, a reused target and concurrent source changes. Use a clean immutable checkout with default profiles for latency measurements.
