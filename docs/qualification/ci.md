# Verify feedback and build costs

Keep PERF-05 and PERF-06 open. The controls below run on the systems revision. Reference hardware, repeated clean schedules and 30 comparable CI runs per graph and cache class are still required. Follow the [Genesis budgets](../genesis/budgets.md) and [QA-01 through QA-07](../../governance/snapshot/chapters/validation.md). No timing limit changed.

The independent build review started at `fd4e1fcf1cb9074270fff9e1212dea0a56473bf3` under Genesis 3.0.0 and Bible 4.0.0. The reviewer owned [the workflow](../../.github/workflows/check.yml) and [its tools](../../tools). The integration and service owners also assigned the relay dependency change. All local inputs were synthetic or previously recorded build files. Keep public launch, signing and enrollment on hold.

## Reproduce the checks

Start with the [pinned tools](../systems/README.md) in a fresh checkout. These commands use Python 3.12.14 with jsonschema 4.26.0 and psutil 7.2.2, Rust 1.100.1, rustfmt 1.11.0, Clippy 0.1.100 and Cargo 1.100.1. Fetch locked dependencies before the offline checks. Run `bash tools/dependencies.sh` separately on Linux for a fresh advisory scan.

```sh
python3 tools/check.py --graph
python3 tools/audit.py --graph
python3 tools/ci_test.py
(cd docs/systems/runs && sha256sum --check SHA256SUMS)
python3 tools/cost.py docs/systems/runs
```

The local checks above passed. The cost replay found an overrun in a previous development attempt. Append `--review` to make individual provisional findings return exit 1. An absence of findings in a partial sample cannot qualify a target. Run the [affected lanes](../systems/README.md) on the integrated revision. The standalone local groups retain their own builds. The workflow assigns shared checks once.

| Requirement | Status and independent evidence | Limit |
| --- | --- | --- |
| W0, PIN-01, QA-01 | Verified the offline pin, manifest coverage, contract fan-out, path ownership and all 512 subsets of nine lanes. The aggregate independently computes the affected set. | Human review still owns policy changes and new runtime edges. |
| QA-02, QA-05, QA-07 | The bad schema exited 1 with `valid case 0 rejected`. Changing V5 open count failed. A real copied core manifest with a renamed rusqlite build dependency failed the declared-edge rule. The independent consumer follows the headless test on the same binaries. | These controls do not establish the entire compatibility window or a future host's semantic behavior. |
| QA-03, RS-03, CORE-04 | Resolved locked minimal and optional trees, checked sources and license policy, inspected install hooks and compared package inventories and digests. Verified the SHA-2 change below. | The scan covers the configured graph. Release rights, native host boundaries and distribution review remain separate. |
| QA-04 | Verified the partial cache classification and reproduced altered crate acceptance. Corrected verification rejected the changed archive before extraction. Scheduled full runs skip the download cache action. | Cache checks assume a clean source and build directory. They cannot certify an already modified unpacked tree. |
| QA-06, RS-04, RS-05, PERF-05, PERF-06 | Partial. Replayed raw build series and job timelines, compared linker and monitor costs, checked deterministic size and time controls. | The shared host saturates. Hold component medians, whole-run memory, no-op targets and latency approval for reference sessions. |
| W11 | Partial. Original failed Mac setup and stale-writer expectation both failed the real aggregate. A fresh verification step now requires the whole plan and artifact set. | No scheduled matrix history, signed distribution, platform approval or 30-run series follows from this review. |

## Fail closed

The old selector skipped `docs/genesis/budgets.md` and a Rust example under `docs/`. It treated `tests/native.pyX` as a Mac test and an unknown integration as Powers. The corrected [selector](../../tools/selection.py) covers both paths on a rename, checks ancestry and runs all lanes on a missing or divergent base, changed Rust manifest, shared input or unknown owner. This conservative union covers removed and added Cargo edges without trusting a new graph alone. Only editorial paths in the root README, systems and qualification notes take the prose shortcut. Changed fenced examples trigger full validation. A disposable Git history confirmed a prose edit, a changed fenced body, a source move, a divergent base and an all-zero base. Linux-only test changes avoid a Mac rebuild. Engine, storage, protocol and CLI changes still reach their Mac reader.

The old aggregate accepted a newly hashed receipt with one command, matching forged exit codes, missing inputs or a different group. [Verification](../../tools/required.py) now regenerates the ordered [command plan](../../tools/lane.py) per group. It checks the revision, base, run, [each group's latest attempt](#repeat-one-lane), input hashes, cache class, working directories, explicit environment overrides, expected and actual exits, durations and process samples. The group receipt names the exact hashes of its graph, stress, package or browser evidence. Missing, repeated or unexpected evidence fails. Historical receipts remain replayable only against the recorded [index](../systems/runs/SHA256SUMS). Hashes detect alteration. They cannot authenticate a malicious runner or approve a changed verifier. Review workflow and gate changes separately.

[Controls](../../tools/ci_test.py) reject rehashed omissions, changed commands or exits, stale attempts, incorrect inputs, malformed timing and a one-byte overrun of CLI, Worker or TypeScript install limits. Synthetic aggregate fixtures also rejected an absent stress record and an ordinary cached receipt in the scheduled plan. These are checker tests. Product success requires the actual jobs. The weekly plan still requires eight clients for 900 seconds on M and the S runtime series. A memory stop still fails. Other days refresh advisories separately. actionlint 1.7.12 accepted the workflow.

## Check dependency costs

* The Linux normal and build trees included core 27, protocol 15, store 49, CLI 55, CLI with Powers 56, Powers 51 or 63 with remote, sync 215 and publication and GitHub each 72 with HTTPS. The Apple arm64 CLI tree had 54 packages and browser Wasm 35. Counts include each root and distinguish resolved versions. Use `cargo tree --locked -p PACKAGE --edges normal,build --prefix none --format '{p}|{f}'` with the relevant features and target. Repeat the isolated minimal builds to detect feature unification.
* The self-host relay was the sole SHA-2 0.10.9 consumer. It calls `hex::encode(Sha256::digest(bytes))`. It now uses [the existing 0.11 family](../../services/self-host/Cargo.toml) locked to 0.11.3 without default allocation or OID features. Inspected the RustCrypto source, known-answer tests, MIT and Apache-2.0 texts and manifest. No build script. Compared both native implementations with Python hashlib over prefixes of repeating bytes 0 through 255, lengths 0, 1, 32, 53, 55, 56, 57, 63, 64, 65, 127, 128, 257, 32,768 and 524,288. All 30 comparisons matched. A test-only LowerHex formatter did not compile on 0.11.3. The comparison used the relay's actual hex conversion. No stored digest, public protocol or migration changed. Revert the manifest and corresponding lock resolution together if needed.
* The relay tree fell from 66 to 65 native packages and 34 to 33 for Wasm with default features off. The combined CLI and native relay union fell from 91 to 84. Their intersection rose from 30 to 36. The relay owner exercised ten native checks, Clippy, loopback restart and restore, release Wasm, Worker dry build, account pairing and publication. The registry lock lost seven entries and gained none. Base64 0.23 enables additional unsafe SIMD by default. Retain the separate CLI 0.22 scalar path pending an independent cost and compatibility review.
* Rehashed all 277 original Cargo archives and the remaining 270 against the two locks. Rechecked the cargo-deny and wasm-bindgen downloads against [the tool](../../tools/dependencies.sh) [pins](../../tools/install-bindgen.sh). cargo-deny 0.22.3 with `--frozen check --hide-inclusion-graph --show-stats` and advisory database `d1dd20eee77ca1ca60ed63d7bc9c0d1db691e284` from 18 December 2026 returned zero errors on both. Duplicate warnings fell from ten to five for base64, syn, thiserror, thiserror-impl and untrusted. The configured maximum database age stays 48 hours. This snapshot cannot clear later advisories.
* In a disposable Cargo home, changed one source comment inside cached hex 0.4.3. `cargo tree --locked --offline -p formola-core` returned 0 and extracted the changed bytes. [Explicit archive verification](../../tools/audit.py) rejected that same file. An invalid hit requires a fresh verified cache. Preserve the failure and investigate the writer before reuse. The workflow caches replaceable downloads only, with separate event, OS, architecture, manager, group, feature scope and manifest inputs.
* Node 24.22.3 and npm 11.19.1 used isolated script-disabled installs. The service lock graphs matched except for package identity. A local inventory after use measured 831,426,177, 831,381,486 and 831,366,220 apparent bytes for accounts, publication and relay, totaling 2,494,173,883 bytes. Web was 622,335,550. A shared writable install would couple their generated tools and failure states. Retain isolated installs and the shared download cache. Audit flags new install hooks and unowned TypeScript packages. Each browser and service dependency tree must stay within 1 GiB. Inventory and human Effect review remain complementary.

## Trace one hosted run

Rechecked [50374165229](https://github.com/Formo-la/Formola/actions/runs/50374165229) at `d56cb028f810d19a5271f54a7172cff79f7857f6` through the GitHub jobs, logs and artifact index. Compared GitHub's six ZIP digests and sizes with the retained bytes, all 12 members with the [recorded index](../systems/runs/9cbe541071e94697053a767c15dd4e921f110415c83a27a6ff452a869c1ddc40.json), all 110 CLI and 117 relay inner checksums and the receipt inputs with the tested Git blobs. All matched. Also confirmed [50375722941](https://github.com/Formo-la/Formola/actions/runs/50375722941) at the documentation successor, where contracts and required succeeded with no selected matrix leg.

The old key hashed seven files. Hashing each matching blob and then the concatenated binary digests reproduced `b8f9ba6b4664ce96e923e249e0ec9ac135fad9f73d2af1e96586686371d13bb8` on Linux and macOS. The services job restored `ec2f62df149cd1230f6e14e27248f440afca8a3f64db19bebd3ba9300fb4a268`, reproduced at `deec904`. This was a partial restore. The three other jobs hit exactly. The revised key includes Rust manifests and compiler pin. The selected feature scope replaces the coarse script-content invalidation.

At integrated revision `ee4ea491fc554dfdf81675d89f06441ad9971ca2` the Cargo lock digest was `b7925b714db719718e0fd23eef8eb4f32de09861d17ce0997513e8ca1b6901bd`. The browser and repository adapter also reference dependencies already present in the lock. The 18 matching blobs in Git order gave expected cache suffix `57c493e618347942caba78acfce64136f79c37ee895765a8910f5d5805e85262`. Confirm the actual key and restore classification in each run. The computed value alone provides no hit evidence.

| Historical leg | Job seconds | Measured command seconds | Main recurring cost |
| --- | ---: | ---: | --- |
| Contracts | 26 | Outside command monitor | About 6 s Python setup and 14 s dependency checks |
| Services | 449 | 412.431 | 108.430 s Rust fixture build, 87.493 s relay package, 66.723 s sync Clippy, 21.727 s npm installs |
| Rust | 235 | 200.978 | 67.038 s CLI package, 31.842 s GitHub tests, 26.483 s minimal Clippy |
| Browser | 135 | 99.980 | 37.311 s bindings and checks, 19.031 s Clippy and 18.485 s Rust tests |
| Mac | 46 | 27.292 | 9.268 s helper build, 17.600 s Swift tests and live children |
| Required | 6 | Outside command monitor | Checkout, artifact download and aggregate |

The [job timeline](../systems/runs/b0846779c653e8808a0ffe2208659691620220447cd3b0f1baf4061d192509b9.json) has 4 s initial queue, 486 s allocation through result, 491 s end to end and 897 summed runner seconds. The services log shows about 2 s for cache restore, 5 s for Python setup, 11 s for Rust initialization, 5 s for Wasm tooling and 4 s for the two uploads. Setup, scheduling, cache save and cleanup are outside command samples. The largest sampled command tree was 1,645,797,376 bytes. Shared pages may be counted twice and short processes missed.

All 73 prior command, directory and expected-exit combinations survived the initial plan refactor. One independent consumer was added beside headless checks. The account fixture then gained the pairing and abort exercise in its existing invocation. On joined builds the Rust runner now packages the relay beside the CLI, off the longest historical leg. Both archives are in its unsigned artifact. The scheduled load build uses the same remapped release flags to permit reuse. Standalone services still package the relay. No additional job or compiled cache was introduced. Measure the actual new critical path before attributing savings.

## Compare build feedback

All 43 archived samples passed their checksum list. The six timing records matched the retained job exports. The [raw series](../systems/runs/README.md) include both failed joined runs. The earlier private CLI edit at `ca66f3e` took 15.428 s. Later medians below use five repeats in each series. The clean samples at `988368d` and `d56cb02` shared Rust inputs. The cached series at `635692c` shared build output. The old check followed the builds and reused their target.

| Historical CLI seconds | Initial | No-op | Private edit | Public edit and caller | Check | No-op check |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Empty output | 46.095 | 0.213 | 1.100 | 1.425 | 17.451 | 0.212 |
| Existing output | 3.178 | 0.211 | 1.122 | 1.305 | 0.635 | 0.323 |

[The revised probe](../../tools/feedback.py) uses an independent empty check directory in clean mode. It now measures incremental check after the private change, identifies priming of an empty warm target, records compiler and input digests and preserves failed command records. Use `python3 tools/feedback.py --series 5 --jobs 4 --dev-only`. Omit `--dev-only` for separate release builds. For warm trials use `--warm-target .local/paired` with a dedicated disposable target. Separate initial priming from the next five trials. Repeat at two jobs on the 8 GiB reference before tuning.

A separate low priority trial started from the audit base with working probe changes on shared x86-64 Linux 6.18.64, four CPU slots, 8,682,168,320 bytes free and concurrent builds. Ran `nice -n 10 python3 tools/feedback.py --series 1 --jobs 1 --dev-only`. The integration owner stopped this attempt after 37 compile starts to free capacity for the joined tests. The clean offline build expected 0 and received SIGTERM, exit -15, at 1,961.586 s. Observed tree peak 395,116,544 bytes and linker peak 86,331,392 bytes over 44 linker samples. The no-op, edit and check steps never started. Exclude this incomplete attempt from medians and retain its budget finding. Its probe SHA-256 was `c9f1f83f74cc48904e8e7b814a558afdf38da51f3144fe8c202fde66b7411652`, tracked-copy digest `4a4baac2d97ae82ac3f337e6911cc60ed0f4ce0b85310cafb1fcc1a09f851db0` and failure record digest `ddef23617fcefa812afb45c9101978f382df75e725688309c22669723007cebd`. The earlier completed series remain the usable baselines.

The monitor previously slept a full 100 ms after each sample. Waiting for exit with the same polling bound reduced median measured `cargo -V` time from 160 to 76.5 ms over ten alternating pairs on the loaded Linux host. Original milliseconds were 153, 158, 174, 235, 153, 147, 162, 169, 144, 165. Revised values were 96, 167, 70, 48, 74, 79, 89, 215, 66, 28. This changes measurement overhead and the resolution of short observations.

Five alternating pairs compiled and linked the [embedded example](../../crates/formola-core/examples/embedded.rs) with Rust 1.100.1, edition 2024, `-Copt-level=3 -Cstrip=symbols` and the same previously built release library `382570380baca5d8d10541d95da3cb58fa6d8623b4d87d63a3900607c5659afb`. Inspected `--print link-args` and executed every output. All ten created and completed the issue and rejected a stale write. This measures the consuming executable with the domain prebuilt.

| Link configuration | Elapsed seconds in pair order | Median | Binary bytes |
| --- | --- | ---: | ---: |
| Stock bundled LLD 23.1.5 | 14.593, 15.544, 12.485, 10.306, 14.742 | 14.593 | 993,680 |
| GNU ld 2.44 with `-Clinker-features=-lld` | 9.762, 21.521, 11.767, 10.486, 9.383 | 10.486 | 971,720 |

The ranges exceed the 10% noise limit. Keep the default linker and diagnostic profile. The earlier line-table-only result lay within the stock build range. A compiler wrapper or a shared compiled cache still needs trusted keys and a clean paired comparison.

The [cost checker](../../tools/cost.py) distinguishes exact hit, miss, clean schedule and mixed restores. It reports first feedback above 90 s, exact-hit path above 480 s or allocation at least 1,500 s, miss above 840 s, scheduled above 2,400 s and sampled runner memory above 12 GiB. The live aggregate has command-only lower bounds. Use completed job timelines for whole-run costs. CLI diagnostic ceilings remain 90 s clean, 2 s repeated, 5 s private, 35 s fresh check and 5 GiB peak. Recheck the other components against the original table. Timing findings require reference repeats before ratification. Keep deterministic byte gates blocking and preserve failures.

## Integrated feedback

The [first complete qualification run](https://github.com/Formo-la/Formola/actions/runs/50396689575) at `a16856cfd7b321a6666f3f07382a163b0b0ad2df` started from `fd4e1fcf1cb9074270fff9e1212dea0a56473bf3`. All four caches missed. Contract feedback took 26 s. Web, macOS, Rust and services took 134, 50, 307 and 387 s respectively. The six successful jobs including aggregation consumed 911 runner-seconds. First allocation to aggregate completion took 425 s. Creation to final run update took 429 s including 3 s before first allocation. Sampled peak command tree was 1,586,307,072 bytes. Hosted job memory outside sampled commands remains unknown. This observation fits the miss ceiling.

Five GitHub ZIPs matched both published size and SHA-256. Both unsigned Linux packages traveled in one archive. Rechecked all 226 inner file digests, both program and archive identities, ten JSON names, tracked input digests and 74 command records for all nine lanes in a separate checkout. The CLI measured 4,432,400 bytes, 2,143,040 downloaded and 6,583,833 installed in that archive. The analogous self-host numbers were 3,614,048, 1,819,311 and 5,666,186. No binary is distributed with this report. See the [job timeline and hashes](runs/5b7c17948da77ad302bf57c0ad7ad6d293ad4e307ffb23b4df13e7c392afd304.json) and [content-addressed receipts](runs/github-50396689575).

One [fresh locked offline CLI trial](runs/760110a682ffdac3f03394a1a2217a6c6b3e0afab6756eaafbcdaed7a4bdb014.json) at `dd41374` used two Cargo jobs and a separate tracked copy with verified dependency archives. The clean debug build took 293.696 s and fresh check took 134.503 s. Repeat build and check took 1.771 and 0.836 s. Private implementation change and incremental check took 2.919 and 0.384 s. A protocol API edit and client build took 3.750 s. Maximum observed tree RSS was 710,148,096 bytes. This series shared the CPU quota with other qualification work. Run `python3 tools/cost.py docs/qualification/runs --review`. It must flag the two clean overruns, even though compilation succeeded. Both remain with the build owner. No compiler, sample count or ceiling was changed to waive them.

The [full repeat](https://github.com/Formo-la/Formola/actions/runs/50399054624) at `604bbbe8609c6a954cfc4c53b60f33e7a1cbf368` includes the final compact audit. All four jobs had exact cache hits. Created at 22:11:02 UTC, it ran from 22:11:06 to 22:18:55 UTC on 18 December 2026. Contracts took 27 s, macOS 40, web 140, services 307, Rust 423 and aggregation 13. That gives 473 s including initial queueing, 469 s on the required path, 950 runner-seconds and a 1,613,287,424-byte sampled command peak. Only 11 seconds remained to the hit ceiling. The slower Rust job included 102.28 s to build and inspect the CLI archive and 84.34 s for self-host. The cache covers downloads. Neither this comparison with a faster miss nor a single successful hit establishes a stable improvement.

A fresh checkout of `604bbbe` reproduced the 74-command plan, all nine lanes, both package identities and the ten receipt hashes. Five ZIP hashes and 226 inner digests agreed. The second timeline SHA-256 was `2bbc3c80fbc4dbc3654fcf442b124bfed02172d8d25253646ddb6f235c1c2bfa`. The CLI archive held a 4,440,976-byte program, 2,147,402 bytes to download and 6,592,409 installed. Self-host sizes matched the preceding build. The document bundle cost 42,569 bytes for the client, 20,857 for the worker, 248,348 for Wasm, 137 for the test document and 4,545 for notices, all gzip. No fonts or shipping interface were included. The separate headless worker compressed to 20,805 bytes.

The same source completed six `feedback.py` iterations with one Cargo job, `--dev-only` and a new dedicated `--warm-target`. Every iteration copied the tracked inputs into another disposable directory. Priming took 278.604 s for build and 77.697 s for check. The latter used the same target as the build. Do not grade either as an already warm trial. The maximum sampled command tree was 478,269,440 bytes. Each subsequent column below is a separate full source copy reusing the target.

| Seconds | 1 | 2 | 3 | 4 | 5 | Median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Build with dependencies | 6.374 | 6.588 | 9.791 | 7.869 | 10.184 | 7.869 |
| No change | 0.312 | 0.332 | 0.239 | 0.777 | 1.061 | 0.332 |
| Check with dependencies | 1.771 | 1.015 | 1.423 | 1.424 | 2.689 | 1.424 |
| No change check | 0.230 | 0.350 | 0.319 | 0.176 | 1.213 | 0.319 |
| Private edit | 1.715 | 2.468 | 4.581 | 3.181 | 3.462 | 3.181 |
| Incremental check | 0.401 | 0.399 | 0.896 | 0.621 | 0.668 | 0.621 |
| Public protocol edit and client | 2.315 | 2.214 | 2.503 | 2.941 | 2.936 | 2.503 |

The repeat and private-edit observations fit their provisional limits. The clean trial remains a finding. The cache checker deliberately distinguishes priming from a cold trial with a separate empty check directory. Large ranges on the shared machine preclude timing ratification.

## Journeys between devices and accounts

22 December 2026, with [decisions 53 to 67](../genesis/decisions.md). The selector has a tenth lane, `journeys`: [the Mac model's account journeys](../../apps/mac/Tests/ModelTests/AccountJourneyTests.swift) on Linux, through the real helper, the real worker and the account and relay Workers in a local runtime. It sits in the Rust group, which already builds those programs. Edits to windows alone select only the Mac lane. The services group, when it holds all three services, also runs [the worker's hosted journeys](../../crates/formola-sync/tests/worker/hosted.rs). [The controls](../../tools/ci_test.py) cover all 1,024 lane sets.

[`tests/native.py`](../../tests/native.py) builds once and runs the journeys between devices side by side, because they mostly wait for each other. On a Mac the windows of devices that sync run meanwhile in a process of their own, since they need the screen and the journeys don't, and so do the journeys on one device. The other windows need only the helper. They run first, while the sync worker and its server are compiled at low priority. What is left follows in one process as before.

**Where the time went.** These journeys had brought the Mac job to 487 s and the services job to 439 s, so the required path went over its 480 s. No test was dropped or shortened for what follows.

- Sixteen devices of one group mostly wait for the server's quota. That test now runs beside the other sync tests, through [`tools/beside.py`](../../tools/beside.py). Together they took 91 s instead of 173, and the services job 320 s.
- Compiling the Rust programs and the Swift tests at once gained nothing. Both use every core, and the Mac job stayed at 470 s. That was taken back.
- Three runs of the windows beside a complete compile on a `macos-15` machine all passed, in 98 to 101 s against 87 s alone. A write with its refresh took 18 ms at most under that load, and the tests allow it 400. The compile took 99 to 107 s.
- Building the Swift tests without their index, or with a third job, made no difference beyond the usual spread between machines: 62 to 70 s.

[The next run](https://github.com/Formo-la/Formola/actions/runs/51221471965) at `a059681` had exact cache hits. From the first machine to the final result it took 341 s: Mac 294, services 305, Rust 285, web 190 and contracts 23, or 1,105 s of machine time in all. Its Mac was also a fast one, so expect more on others. The same 249 Mac tests ran as before.

GitHub has few macOS machines, so little depends on one. [The Mac interface workflow](../../.github/workflows/interface.yml) builds the three Workers in a Linux job, which took 45 s, and hands them to the Mac job. A job that never got a machine shows no steps and ends as cancelled. Repeat only that job. In the Mac interface and development builds that works for a day, as long as the files another job hands it are kept. A failed step is a real failure.

## Repeat one lane

23 December 2026, from main `971f936`, under QA-01, QA-07 and PERF-06. Owned paths are [the workflow](../../.github/workflows/check.yml), [the verification](../../tools/required.py), [its controls](../../tools/ci_test.py) and this section. Intended outcome: a run whose Mac lane got no machine turns green once that lane has passed, without running the others again.

**What went wrong.** GitHub often has no Mac to spare. "Re-run failed jobs" then repeats only that lane, but the final check took evidence from its own attempt alone and failed with `missing group`. [Run 51132904423](https://github.com/Formo-la/Formola/actions/runs/51132904423) passed its last lane in attempt 3 and stayed red through attempt 13. Only running everything again helped, and that needs another Mac.

**The rule.** Each group counts as it ran last. A group that didn't run again keeps its evidence from an earlier attempt of the same run, which has the same commit, base and plan. Once a group runs again, its earlier evidence is stale and isn't read, so a later failure always wins over an earlier success. A lane can also run again and end without evidence. GitHub then reports its conclusion, also in every later attempt, and the final check refuses anything but success.

What counts is checked in full, as before: run, commit, base, input hashes, command plan, exits, artifact hashes and budgets. A lane's records must now lie beside its own receipt. A second receipt there, an unknown group or a later attempt than the present one is refused.

A lane that counts from a later attempt shows as a notice on the run. If it failed before, that failure still needs an owner.

**Seen on real runs.** [Run 51276134663](https://github.com/Formo-la/Formola/actions/runs/51276134663) with all ten lanes, on the first version of this change:

| Attempt | What ran | Final check |
| ---: | --- | --- |
| 1 | Everything, cancelled while the Mac lane had no machine | Red |
| 2 | The Mac lane, 6 min | Green, with the Mac from attempt 2 and the others from 1 |
| 3 | The web lane, cancelled before it left evidence | Red, although its evidence of attempt 1 was complete |
| 4 | Only the final check | Red, GitHub still reported `cancelled` |
| 5 | The web lane | Green, with evidence of attempts 1, 2 and 5 |

The evidence kept from run 51132904423 passes at attempt 3 as well. It is refused at attempt 2, without its Mac lane and with a later failure.

**The controls** decide on complete evidence of all ten lanes, of single lanes and of a scheduled run. They start the script as the workflow does and check every value it is handed. A reviewer found no wrong result in 210 cases and 19,747 random histories, but 18 of 38 deliberate mistakes that no control noticed, several of them in older rules. Now each of these 38 and 18 more is noticed.

**How GitHub keeps the files.** Evidence stays for 30 days, as long as a run can be repeated. Repeating single jobs keeps the files of earlier attempts, and running everything again removes them. Each artifact is unpacked into a folder with its name, so two attempts can't overwrite each other. A single artifact is unpacked without that folder, so only its receipt names the attempt.
