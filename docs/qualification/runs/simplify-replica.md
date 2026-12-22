# Replica review and enrollment

[SY-01–08](../../genesis/replication.md) • [Public boundary](../../../crates/formola-sync/README.md) • [Earlier encrypted evidence](../encrypted-closure.md)

The [native operator helper](../../../crates/formola-sync/src/bin/formola-sync/main.rs) formerly encoded an in-memory portable archive, verified it, discarded the recovered workspace and repeated verification and hydration for review. [RecoveryKit::retrieve_view](../../../crates/formola-sync/src/exchange.rs) consumes verified frames once. Portable encrypted export, hosted owner sessions and offline inspection retain their separate contracts. A review includes the signed generation, time and potential gap. Forking still needs approval and never restores an enrolled identity or later edits.

Enrollment [projects the checked workspace](../../../crates/formola-sync/src/checkpoint.rs) before storing accepted rows. Confirmation reopens the saved archive and independently reconstructs those bytes from accepted rows. A changed projected row blocks confirmation. Recipient adoption verifies the whole retained roster once and fetches an extra outbox page only to authenticate an advanced receipt. It still replays the full ordered overlay and rejects a changed local head.

## Matched local observations

Locked Rust 1.100.1, Linux x86-64, dev profile without debug info, one build job, private memory-backed scratch, shared host. Each measurement cell lists fresh processes in observation order. Each pair gives elapsed µs / process high-water KiB from Linux VmHWM. Trials shared warm OS caches. These samples establish work removal under controlled inputs. They cannot establish installed-device budgets.

Use [the synthetic consumer](../../../crates/formola-sync/src/e2e.rs) in disposable checkouts. For each series create one workspace named `Synthetic cost` with 256 `issue.create` calls, sequential titles `Synthetic item 0` through `Synthetic item 255`, fresh IDs and 8,192 ASCII x bytes per body. Keep generated credentials in private pipes. Use `Instant` around only the operations below. Start a fresh child from each locked test binary and read its high-water mark immediately afterward.

### Operator review

Enroll at time 10, publish generation one to the real self-host loopback relay, advance the kit and issue a recovery ticket. Each child imports the same kit before timing. Check the name, generation, time and gap. Exclude fork and approval time. Count returned frame data via `wire::TRAFFIC.get()[1]`, excluding transport headers.

- A uses `retrieve` followed by `inspect` at `af33b6b7de923be8a8c6e313f5ac2ca1070dbd2e`.
- B uses the intermediate one-pass `retrieve_view` path with borrowed `State::join`.
- C consumes the JSON via `State::join_owned`, using the same domain validation. Serialized bytes are unchanged. A suspended cut compares exact bytes, so a field-order change would matter.

| Series | Path | µs / KiB | Median |
| --- | --- | --- | --- |
| Pilot, ABBA ABBA | A | 2170487/36352, 2050141/35684, 2076886/36304, 2113417/36424 | 2095152/36328 |
| Pilot, ABBA ABBA | B | 892551/28412, 928092/27708, 1009484/28516, 955760/29460 | 941926/28464 |
| Interrupted, ABC CBA BCA A | A | 4551733/36588, 3600539/36428, 4003331/37496, 3042648/36548 | — |
| Interrupted | B | 1274951/28856, 1589733/29468, 1458228/29540 | — |
| Interrupted | C | 1694345/28348, 1517476/28528, 1503530/28876 | — |
| Final, ACCA ACCA | A | 6128478/37136, 7183842/36764, 6168265/36920, 6310198/37080 | 6239232/37000 |
| Final, ACCA ACCA | C | 6165277/28360, 4435321/28740, 5512566/28500, 4103678/28720 | 4973944/28610 |

The pilot returned 2,327,579 bytes every time. The next series returned 2,327,670 bytes per success and stopped on trial eleven with `Throttled(5)`. No statistical claim about B versus C follows. Keep the failed trial separate.

A 32 MiB transfer needs at least 64 pages of 512 KiB. A slot allows [60 calls per minute](../../genesis/hosting.md). Discarding progress on the minute boundary risks repeated restarts. Foreground upload and download now retain the current index during at most two cancellable waits, with one exact repeat per affected page. An unknown response, a missing delay, a delay above 60 seconds or another throttle on the same page returns to the caller. Ordinary exchange limits stay intact. Loss of the process still requires a fresh download.

The last matched run used 2,327,526 returned bytes each time. Its median fell from 6.239 to 4.974 s under heavy shared load. The first candidate was slower than its paired control. To isolate minute pressure, a fresh worker fixture issued 58 explicit synthetic foreground triggers after bootstrap in the same UTC minute. With 48.068 s remaining, the recovery worker stayed active and delivered its review without relaunch. The decline completed in 49.181 s. A subsequent approved recovery took 0.394 s. This exercises a real quota window, with no change to service allowances. It did not test crash-resumable staging or a full 32 MiB generation.

The timed runs precede final [throttle validation](../../../crates/formola-sync/src/wire.rs). A v1 throttle may omit the delay under the [relay contract](../../../contracts/hosted/README.md). This requires a new trigger. Only an explicit positive integer permits waiting, with 1–256 ms added to the server minimum. Abandon the retry one second past that minimum. Focused tests cover malformed and conflicting replies, omitted delays, cancellation, the real wait and the two-device path.

### Enrollment preparation

Open the same never-enrolled database before each timed `Enrollment::prepare(&w, &Relay::loopback(1234), None, 10)`. Check matching handles and floor one. Verify the original database and empty sync record after each series. A uses the checked rows round trip, B projects directly. Run ABBA ABBA twice with separate workspaces. No activation, network or confirmation in these timings.

| Series | A | B |
| --- | --- | --- |
| 1 | 2340346/40228, 2199545/39468, 2228506/39268, 2337902/40336 | 1912277/39116, 2265190/39224, 1988470/39244, 2194806/39304 |
| 2 | 2479784/39320, 2966754/39328, 2707312/40788, 2468848/39324 | 2109150/39356, 2106850/39528, 2160382/39176, 2174445/39260 |
| Median | 2404597/39398 | 2134766/39252 |

One candidate took longer than its adjacent control. The preparation ranges overlap. The memory difference is small. This eliminates an unnecessary reconstruction, while initial setup, recipient cuts and recovery still require full validation and bounded in-memory archives.

## Checks

Use the pinned toolchain and an isolated loopback host. Run the [crate checks](../../../crates/formola-sync/README.md) and `cargo fmt -p formola-sync -- --check`.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=1
cargo build --locked -p formola-self-host
cargo build --locked -p formola-store --example store_perf
target=$(cd "${CARGO_TARGET_DIR:-target}" && pwd)
export FORMOLA_SELF_HOST="$target/debug/formola-self-host"
export PROBE_SEED="$target/debug/examples/store_perf"
FORMOLA_REPLICA_PROBE=S cargo test --locked -p formola-sync -- --include-ignored --test-threads=1
APPEND_128=1 cargo test --locked -p formola-sync --lib e2e::catch_up -- --exact --ignored --nocapture
```

At the baseline, 34 library tests passed. Before the final throttle parser change, the full run passed 36 library and five custody tests with the seed and S probes enabled, plus formatting, all-target Clippy with warnings denied and `python3 tools/check.py`. Controls included interrupted receipts, stale review, cancellation during a wait or on the last page, rotation, declined recovery and a mismatched enrollment projection.

The separate seeded append run verified all 200 bodies and both stores. Under concurrent builds and browser trials, elapsed seconds through owner / both / comparisons were 1.005 / 2.650 / 4.038 with 96,206 encrypted bytes per direction before the retry fix, then 2.072 / 3.462 / 6.071 with 96,203 bytes. The wire counts fit 96 KiB. The comparison times exceed 3 s, and the latter missed 3 s through application too. Preserve the [earlier shaped series](../closure.md#shaped-catch-up). Neither series establishes installed performance.

A separate temporary Linux socketpair client followed the [existing native fixture](../../../apps/mac/Tests/SessionTests/CustodyTests.swift) for enrollment, initial publication, saved kit update and recovery. It checked the review and declined once, leaving empty staging. Approval produced a distinct workspace and incarnation with SQLite integrity OK and zero sync records. The original owner resumed unchanged. This isolated test used synthetic in-memory custody. It excludes installed Keychain behavior, physical devices, real accounts and production enrollment.

## Integrated replay

At [e45c95a](https://github.com/Formo-la/Formola/commit/e45c95abdd188f196e0a7063077f98c6adb7a16a) the full suite above with two build jobs, offline Cargo and disposable memory-backed storage passed 37 library tests including the S probes and five custody tests. The relay and generator were rebuilt against this checkout. The hosted services suite also passed. Six separate uninstrumented loopback trials alternated replace and append. Time through the 200 body comparisons in µs was 587738, 831215, 629247, 605345, 751719 and 542910 respectively. Head equality, accepted-state and both store integrity checks ran after the timing mark.

Repeat the [delay experiment](../closure.md#shaped-catch-up) on a disposable archive of this commit. Each trial used a fresh participant and six HTTP 200 delta messages through the local simulator at 10 Mbit/s with 40 ms per leg. Discard setup packets before `delta begins` when totaling deltas. Sum the last two columns of the simulator trace and require equal counts that match the two encrypted totals. Check the preceding two against the framed totals separately. Times are cumulative µs.

| Mode | First applied | Both applied | Bodies checked | Encrypted each way B | Framed up / down B | HTTP up / down B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Replace 1 | 413066 | 989377 | 1210233 | 44894 | 46445 / 46848 | 47863 / 47704 |
| Append 1 | 473907 | 1107237 | 1303596 | 96203 | 97754 / 98157 | 99172 / 99013 |
| Replace 2 | 453057 | 919614 | 1109698 | 44892 | 46443 / 46846 | 47861 / 47702 |
| Append 2 | 482675 | 1020223 | 1262436 | 96207 | 97758 / 98161 | 99176 / 99017 |
| Replace 3 | 429716 | 923817 | 1125792 | 44892 | 46443 / 46846 | 47861 / 47702 |
| Append 3 | 489144 | 1015155 | 1175458 | 96208 | 97759 / 98162 | 99177 / 99018 |

Median / worst / population SD through comparisons in seconds were 1.126 / 1.210 / 0.044 for replace and 1.262 / 1.304 / 0.053 for append. All fit 3 s and 96 KiB of encrypted bodies in this simulation. The earlier slower results stand. No rendered confirmation, production service, packet loss, TLS cost, real device keys or independent hardware was measured.

| Input | SHA-256 |
| --- | --- |
| Instrumented test source | `aff1466a46315b0c3f5c7149a15605483d54b190892ecff32ca93af036ba4ef4` |
| Test executable | `29047dd2cd3d87320ef01c181db869e9d65216051921b695fd9d894c9afc0d92` |
| Relay | `e97e536fecc7caca210b1560d49d52fc602d2be6f5c19eae7dc74ddf9ed74e81` |
| Generator | `c588716a3b83c9fbde10b0134bfc1ca666d5112f18ac39da4facc87fb953bc34` |
