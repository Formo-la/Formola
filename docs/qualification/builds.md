# Compile and CI remediation

This follows the [prior review](ci.md) at [22c7b4d](https://github.com/Formo-la/Formola/commit/22c7b4dca5f06ec33927ee6e51dad22b2f7350b9). The [PERF-05 and PERF-06 limits](../genesis/budgets.md) and [RS-05 controls](../../governance/snapshot/chapters/rust.md) still apply. All numbers below use the pinned compiler and default profiles.

## Remove duplicate compiler work

Cargo resolved two host and target variants of the same JSON parser for the local CLI. The schema generator required a host parser. Its transitive serde_core needed only std. The actual client needed std and result. A normal dependency tree by name and version hid this difference.

The [wire table](../../crates/formola-protocol/src/fields.rs) now contains the generated method, key and enum checks. Everything after the digest declaration in the old build output matched the generated body byte for byte. The SHA-256 of the complete new file is `8b0e6dbd747028755bf0067f6bed3660861bf1447cbd49f3fcef569db9b8580e`. The [Cargo build script](../../crates/formola-protocol/build.rs) checks both the raw schema and table body against the header. It supplies the schema digest to the same public constant. This retains one hashing dependency on the build host and removes its JSON dependency. Runtime dependencies, contract bytes and the lockfile were unchanged by this edit.

After an approved schema revision, run `python3 tools/protocol.py` and review the generated diff. A local Cargo build checks consistency with the recorded hashes. Anyone editing both the table and its digest could make those hashes agree. The [contract gate](../../tools/check.py) therefore uses the reviewed schema manifest and [generator](../../tools/protocol.py) to reconstruct every byte. A validly rehashed table from a different required-field set failed the gate. Neither generation nor Python is required for a normal Cargo build.

### Local evidence

Linux x86-64 6.18.64, Rust 1.100.1 (20ddd0171), Cargo 1.100.1 (3acc79c0c), one job with four shared CPU slots. Concurrent compilers competed for CPU. The initial locked offline CLI build started with empty output, took 226 seconds as reported by Cargo and exceeded the 90 second ceiling. The bundled SQLite build script ran for 37.07 seconds, core for 35.34 and store for 15.68. No compiler wrapper, debug reduction, replacement SQLite, alternate linker or shared compiled cache was introduced.

The CLI emitted 71 compiler artifacts before the change and 68 afterward. The second build reused 65 fresh artifacts. Its elapsed time cannot establish a cold speedup. Comparing full package ID, target and enabled features isolated exactly three removed artifacts and no added variants. The superseded JSON library and serde_core library and build script named five files totaling 20,412,461 apparent bytes. This counts intermediate file lengths only. The original single-job timings attributed 8.09 seconds to the redundant serde_core library, 0.37 and 0.04 to building and running its script and 5.10 to the redundant JSON library. The 13.60 seconds are work charged to removed units in that run. Parallel builds can overlap them.

Two disposable copies of the initial checkout isolated the protocol change. The second received only the updated protocol crate. Both checks used empty targets and verified offline dependencies. All reported artifacts were newly built.

| Standalone protocol check | Cargo artifacts | User + system CPU seconds | Elapsed seconds | Target file lengths, bytes |
| --- | ---: | ---: | ---: | ---: |
| Original | 27 | 55.928 | 189.842 | 75,333,030 |
| Revised | 21 | 33.706 | 168.539 | 51,445,026 |

Both checks produced target metadata for serde_core and serde_json. Only the first produced additional host libraries for them. CPU totals use differences in child resource usage around each Cargo invocation. File lengths include intermediates and can count hard links twice. One pair on a busy system cannot qualify a median. The standalone protocol check also has a different graph from the end-to-end CLI check.

Appending one space to the schema and separately to the table in the disposable checkout made Cargo exit 101 each time with the stale table diagnostic. Restoring the inputs returned exit 0.

Three protocol unit tests, strict Clippy, formatting, the process-level qualification and headless suites passed after the change. The locked graph still reported 27 core, 15 protocol, 49 store and 55 minimal CLI packages. Both the graph and the actual compiler outputs matter here.

Run each revision in its own disposable checkout and fresh target with verified downloads. For isolated protocol measurements substitute `check` for `build` and `formola-protocol` for `formola-cli`. Keep any raw JSON or HTML local because it can contain machine paths.

```sh
python3 tools/check.py --graph
cargo build --locked --offline -j 1 -p formola-cli --timings --message-format=json-render-diagnostics
```

The [feedback probe](../../tools/feedback.py) now retains compiler artifact counts, repeated target names, rebuilt counts and child CPU seconds. CPU seconds sum user and kernel time across children. Parallel compilation can consume more CPU seconds than wall seconds. The probe discards raw messages containing paths. Run `python3 tools/feedback.py --series 5 --jobs 4 --dev-only` on the reference host, then repeat with two jobs on the 8 GiB reference. Preserve the empty check target separately from the build. Keep the 90, 2, 5 and 35 second CLI thresholds for clean, identical, edited and fresh check trials and the 5 GiB Rust peak.

## Balance the joined Linux runners

The [plan](../../tools/lane.py) keeps both Linux archives together to reuse release intermediates. For ordinary joined native, Powers and web selections the browser runner builds the archives after checking cached downloads and before executing browser tooling. The scheduled native load test retains the release builds on its own Rust runner. Without native, the relay runs its own packaging. Each product still compiles separately, with its own actual dependency inventory, remapped paths and package checks. The [matrix](../../tools/selection.py) names the products in its download cache scope and flags the upload owner. The [aggregate](../../tools/required.py) checks that each digest belongs to the assigned runner.

A disposable comparison against the original plan matched the complete multisets of commands, working directories, environment overrides and expected exits for all 512 lane subsets, both ordinary and scheduled. [Controls](../../tools/ci_test.py) cover those selections and the placement, archive preflight, upload and full stress obligations. A synthetic replay using the archived command rows and new package ownership passed the aggregate. Rebinding one digest to the other runner failed. Actionlint accepted the workflow.

| Historical run | Packaging seconds | Longest monitored leg, original | Same commands, modeled reassignment |
| --- | ---: | ---: | ---: |
| [50396689575](https://github.com/Formo-la/Formola/actions/runs/50396689575), miss | 128.083 | 351.435 services | 351.435 services |
| [50399054624](https://github.com/Formo-la/Formola/actions/runs/50399054624), hit | 186.627 | 386.912 Rust | 287.816 web |

The replay kept the duration of every recorded command fixed. Actual elapsed time depends on runner speed, contention, downloads, uploads and scheduling. Use observed jobs for qualification. The full hit ceiling remains 480 seconds, with strictly less than 1,500 allocated runner seconds. Retain the 90 second first feedback, 840 second miss and 2,400 second schedule ceilings and the 12 GiB runner limit. The two historical runs cannot establish a new latency distribution.
