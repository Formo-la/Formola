# Integration handoff and measured results

> Historical systems record. Use the [current qualification](../qualification/README.md) and [client handoff](../qualification/handoff.md) for the revised implementation.

The [integration guide](README.md) gives commands and contracts. The [release record](evidence.md) defines the holds. Headless integration is open on synthetic workspaces. Distribution, enrollment and claims of platform support remain closed. This report covers the private source as of 18 December 2026. Every endpoint used for product tests was disposable, loopback or in memory. No user data, OAuth registration, external post, real account enrollment, model invocation or deployment was required.

## Source chain

| Change | Revision |
| --- | --- |
| Governing project release | [Genesis 3.0.0](https://github.com/Formo-la/Formola/tree/ccc1cdff0b18b646c34067ac0b4d8fe0bdc16a40) |
| Governing reusable release | [Bible 4.0.0](https://github.com/Formo-la/Bible/tree/2f8ce11cd1853f8b848bcc50eb3c79074b17eb61) |
| Local 2.0 contract and enforcement | [ca66f3e8bdb874ec591b4b29ece48845162bf13a](https://github.com/Formo-la/Formola/commit/ca66f3e8bdb874ec591b4b29ece48845162bf13a) |
| Systems, integration tests, packages and scoped holds | [529a6a8164721242d4e1cee92db6cb80c30cc00d](https://github.com/Formo-la/Formola/commit/529a6a8164721242d4e1cee92db6cb80c30cc00d) |
| Reproducible Rust to Worker checks and isolated Mac toolchain | [635692ce8dba3fdff92818b4766c514784f74328](https://github.com/Formo-la/Formola/commit/635692ce8dba3fdff92818b4766c514784f74328) |
| Writer verification and Node license boundary | [deec904c2cf6c52f6f10b694d02d145e31bbc1a9](https://github.com/Formo-la/Formola/commit/deec904c2cf6c52f6f10b694d02d145e31bbc1a9) |
| Joined owner recovery and validation scheduling | [988368dfb5be8265e6f4c3ec8f14ec408da060c2](https://github.com/Formo-la/Formola/commit/988368dfb5be8265e6f4c3ec8f14ec408da060c2) |
| Concurrent service checks and affected consumers | [d56cb028f810d19a5271f54a7172cff79f7857f6](https://github.com/Formo-la/Formola/commit/d56cb028f810d19a5271f54a7172cff79f7857f6) |

Use the last tested commit or its documentation-only successor. Verify a checkout with `git diff --exit-code d56cb02 HEAD -- . ':(exclude)README.md' ':(exclude)docs/systems/**'`. No change was made to the governing snapshot or the upstream Bible. The local schema SHA-256 is `b78f7d1185d40939477ab387f36b9dfa6401ab7b018a572f4afec41313ef0dee`. The joined Cargo lock SHA-256 is `99684bec26fa9a5472f52e29cdd0eb2a78a0a2a0598dd0dd88e9b7962e382093`.

## What was exercised

- W0 to W3. The versioned contract and negative controls run independently. There were 25 domain, three protocol and 17 store tests plus the executable storage documentation test. [Embedded Rust](../../crates/formola-core/examples/embedded.rs), [another SQLite writer](../../crates/formola-store/examples/independent.rs), [CLI and stdio](../../tests/headless.py) and the Swift consumer used the public boundaries. A lock timeout is distinguishable from a stale revision. Two contenders must have exactly one winner. The loser has no receipt. Exact replay after the barrier must be stale. The revised writer test passed five consecutive isolated repeats.
- W4 to W7. Terminal presentation remains delegated. The [Swift process package](../../apps/mac/README.md) ran two tests on Linux Swift 6.2.3 and an Apple arm64 macOS 15 runner with Swift 6.1.2 and Xcode 16.4. These checked the fake peer and two live child processes, a stale edit, a final change cursor and restart. The independent Effect and Chromium suite passed eight tests. Negative controls checked forbidden imports and discarded effects. No native product shell, production document, phone or assistive-technology test is implied.
- W8 and W9. Nineteen Rust tests included two-device exchange, removal, retained conflicts, interruption and account requests. Three independent age payload hashes matched and fourteen malformed or unmatched inputs were rejected. The self-host unit and transaction tests, the packaged relay and the operator probe exercised real SQLite, identical retries, mailbox, process restart and restore into a separate directory. These checks use ephemeral protection and synthetic credentials. There is no qualified production key store.
- W10. Seven repository adapter tests, fourteen broker tests, the Python and Node MCP consumers and the separate real process controller exercised cancellation, authorization, plugin supervision and independent verification. The intentionally broken client exited 42 as required. In another network-isolated OpenCode 2.6.3 trial, both cold listings said no servers were configured. The delayed shared listing connected after 20 seconds. Keep named vendor support unadvertised. Use the [machine guide](../../contracts/machine/v1/README.md) and [independent probes](../../integrations/powers/CHECKS.md).
- W12. The [Rust account fixture](../../crates/formola-sync/examples/account_fixture.rs) sent fourteen account requests over private pipes and seven binary requests through an isolated loopback bridge into Miniflare. The in-memory provider returned a single verified identity. The test discarded a reservation response and replayed the same intent. It checked identical receipts, kit readback, two refusals to disclose an unpublished generation and sign-out. The first activation was cancelled before dispatch. With a replacement ticket the client encrypted and published a checkpoint, verified the owner slot and restored the private issue into a fresh workspace with no sender authority. Recovery rejected a mixed session and operator ticket. The bridge checked the exact routes, session and header recipients and looked for the issue text in both directions. The deliberate bad child returned a nonzero exit and only a fixed diagnostic. Separately the Worker trace checked device and browser flows, invitation races, roster change, recovery limits and revocation. Two simultaneous invitations yielded one grant and one conflict. The losing reference could not pair. At 18 of 19 slots, two new accounts raced. One reservation succeeded, exact replay returned the same receipt and the other request remained throttled. Neither account could discover an unactivated reservation. Both concurrent tests passed twice locally. Run the [joined commands](../../crates/formola-sync/README.md) after the [service builds](../../services/README.md).
- W13. Thirteen local publication workflows and three transport checks passed. [The joined fixture](../../integrations/publication/examples/hosted_fixture.rs) drove eleven requests into the staged Workers. It verified recipient-specific headers, explicit permits, Unicode allowlisting, withheld reply and reconciliation, retained expiry, stable URL, withdrawal, badge and owner emergency removal. The in-memory read returned 404 for removed copies. The public viewer, creative images, actual HTTPS deployment and operating procedures remain unqualified.

## Local packages and costs

The local unsigned archives were built with the pinned compiler, release profile, path remapping, stripping and normalized archive metadata. They are for private Linux x86-64 integration. Both require the platform loader, libc, libm and libgcc_s. SQLite is bundled. The notices include Rust library copyright and the compiled Cargo dependency inventory. No CLI networking provider was linked. The unpacked CLI passed its 110-entry hash list and the entire documented example. The unpacked self-host relay passed the operator probe. Rebuild with `python3 tools/package.py cli` and `python3 tools/package.py self-host`. Verify the hash belonging to the exact build you use. Different runner toolchains and native linkers can yield different bytes.

| Local product | Executable bytes | Archive bytes | Sum of installed files | SHA-256 of local archive |
| --- | ---: | ---: | ---: | --- |
| CLI and private helper | 4,222,728 | 2,050,587 | 6,373,477 | `4d98322ea914e0628df8dc5f96ba2b89a82caee0c2db9d8435e1e5e07bdfac71` |
| Self-host relay | 3,644,120 | 1,829,257 | 5,697,034 | `91682c924bce97cb672940740c65b505bd4b6cba78550f0f1fb128fa0b3449bb` |

The stripped release embedding example measured 980,472 bytes. An empty Rust 2024 host built with the same compiler and optimization measured 332,416 bytes, giving a 648,056-byte difference. The example actually created and finished an issue and refused a stale update.

The integrated browser package contained 121,970 bytes of client JS, 58,619 bytes of worker JS, 853,553 bytes of Wasm and 45,869 bytes of notices. The corresponding gzip sizes were 41,313, 20,807, 283,009 and 4,545 bytes, totaling 349,674. This leaves 174,614 bytes before the proposed total, including all future page assets. It leaves only 3,711 bytes in the proposed Wasm allowance. Delivery, JavaScript execution, initialization and cached performance still require measurement of the complete route. The only direct runtime npm dependency of the browser and each Worker is Effect 4.2.1. Node license checks restrict the MPL Lightning CSS and LGPL Sharp platform packages to development. Keep build tool binaries out of shipped archives and reconsider notices before distributing any native tooling.

A [fresh cached-return run](browser-probe.md) used Chromium 156.0.8078.79 and the exact integrated test assets. It followed the initial 1,550 ms observation on the earlier busy host. With one warm tab per viewport, each of 100 offline navigations returned the seven open issues. No server request reached the listener during those measurements. At 1280 × 800 median, p95 and maximum were 152.102, 269.777 and 672.006 ms. At 390 × 844 they were 142.965, 237.090 and 302.895 ms. These runs ended at an engine response with client shutdown. They exclude a real document, painting, device and browser startup, so the 600 ms cached target still needs full-route testing.

## Runtime measurements and stop

These are observations from a shared Linux host. The [measurement protocol](../genesis/budgets.md) takes precedence for qualification. Seed 41 generated the same deterministic 10,000-issue digest twice. Each issue received two changes, with every fifth issue completed. SQLite integrity, exact counts and a search with empty continuation pages were checked.

| Measurement | S, 100 issues | M, 10,000 issues |
| --- | ---: | ---: |
| Database bytes | 1,040,384 | 92,966,912 |
| Sidecar bytes after passive checkpoint | 4,227,000 | 4,297,040 |
| Reopen during fixture generation | 63 ms | 5,252 ms |
| Verification during fixture generation | 44 ms | 5,633 ms |
| Create, edit, complete or relabel p95 | 20.311, 17.937, 22.593 ms | 23.769, 24.384, 24.193 ms |
| Get, history, filtered page p95 | 0.111, 0.044, 1.612 ms | 0.090, 14.801, 26.876 ms |
| First near search hit p95 | 2.296 ms | 19.079 ms |
| One distant search through every continuation | 0.263 ms, 1 page | 608.592 ms, 81 pages |
| Warm CLI starts to 50 rows and exit | 100 starts, median 76.906 ms, p95 153.053 ms | 5 starts, median 4,263.742 ms, range 3,717.506 to 5,679.606 ms |
| Helper hello and first page from spawn | 44.663 and 48.890 ms | 3,730.962 and 3,800.124 ms |
| Helper high water at first page | 9,348 KiB | 327,608 KiB |

The M operation and storage figures use the later stress setup on the corrected store. The launch figures use the corrected command on the earlier generator's disposable workspace. The first M generation overlapped the reader-race fix and gave a 7,639 ms reopen. Its write p95 values were 35.380, 36.357 and 35.897 ms. The later generator and earlier generator agreed on the digest and database size. Each ordinary read used ten warmups followed by 200 measurements. The write samples excluded the first ten issues. The first launch after generation never counts as a cold boot.

The M trace **stopped before mixed operations** on ten consecutive samples over the 40 MiB per-process rule. It returned exit 3. At the stop the largest observed helper high water was 108,232 KiB and summed RSS was 552,552 KiB, including shared pages. No 15-minute pass, L extrapolation or reference-device result is claimed. The S trace completed. Keep the full trace as a release blocker. Do not turn its resource exit into a passing test.

The [store load](../../crates/formola-store/src/database.rs) materializes and verifies every authority row on open and after external writes. The [query](../../crates/formola-core/src/read.rs) rebuilds and orders candidates for scan continuations. These paths explain why first-page cost grows with workspace size. The storage owner should bound hydration and reuse revision-scoped scan work under the same Rust semantics. Check corruption refusal, stale snapshots, grants and all recovery controls after any change. A second reducer or skipping integrity checks would invalidate the evidence. Keep M and L performance, full stress and supported-device claims on hold.

## What it takes to catch up

The [repeatable probe](sync-probe.md) attaches a counting bridge to a disposable local relay. Two debug clients paired and installed a complete S checkpoint. Each run used two private installations, a release relay, a simulated 10 Mbit/s link and 80 ms of added round-trip time. Each of the 100 issues received a different 128-byte body while offline. The fourth run instead appended those bytes to each existing 512-byte body. Reconnect triggered the owner. Focus immediately triggered the recipient. The harness verified generation two, position 100, no remaining outbox on either side and both copies of all 100 fields. These triggers execute immediately. They do not measure the separate deferred commit timer or any user interaction.

| Trial | Sender current, s | Peer current, s | Both verified, s | Encrypted bytes in each direction | Total HTTP request and response bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Replace 1 | 1.681 | 2.297 | 2.449 | 105,564 | 121,012 and 133,338 |
| Replace 2 | 1.135 | 1.714 | 1.861 | 105,571 | 121,019 and 133,345 |
| Replace 3 | 1.132 | 1.734 | 1.878 | 105,558 | 121,006 and 133,332 |
| Append 128 | 1.479 | 2.207 | 2.379 | 156,914 | 172,363 and 184,689 |

Each delta required two head reads, two appends and two pulls with no retries. The 30 earlier setup requests included the owner activation, pairing, cut and checkpoint. Setup used 320,670 to 320,812 request bytes and 164,989 to 165,115 response bytes. The [full observations](runs/707f4bcad8ba743fff82481de87c585e008dbe3cd163f43c6e2cecb3d42e60af.json) separate HTTP, envelope and encrypted payload costs. Every 128-byte trial exceeded 98,304 encrypted bytes before envelope and HTTP costs. The three-second target still needs a supported pair, repeated reference trials and complete presentation timing.

An [earlier series](runs/b48245183e8cde0bbad0d66d12149b55f6bad1aef8b19474c15dfffff0120bdb.json) used 10,485,760 bits/s, 4.86% faster than specified. Replacement trials took 1.910, 1.906 and 5.243 s through verification with 105,370 to 105,725 encrypted bytes per direction. Appending took 3.760 s with 157,010 bytes. The last two overlapped a clean build. The table uses the corrected link rate of 10,000,000 bits/s in a separate series after the clean builds finished. A shared Linux host and userspace delay cannot reproduce real device scheduling or packet loss.

The [v1 encoding](../../contracts/sync/README.md) carries one event per affected entity, a batch stamp and individual MLS framing. A longer replacement transmits the complete new field. Do not use the title-only smoke test to qualify a body change. On `deec904`, three unshaped trials using short titles and the same issue IDs moved 93,604, 93,772 and 93,490 bytes per direction in 1.459, 1.942 and 1.187 seconds before confirmation reads. To revisit the overage, compare explicit byte encodings of stamps and identifiers under a separately versioned reader, retain authenticated group and order checks, regenerate vectors and subject the changed framing to independent review. Do not discard metadata or compress mixed sensitive and attacker-supplied inputs to meet the limit.

## Build cost and feedback

Use the [sample index and hash list](runs/README.md). Compiler work was measured on shared x86-64 Linux, four CPU slots and 16 GiB of memory, with the stock Rust 1.100.1 linker, default development and release profiles, four jobs, pre-fetched dependencies, offline Cargo and no compiler wrapper. All mutations were made in disposable copies. `tools/feedback.py` changes a private CLI string, then renames a protocol API and its caller. It leaves the source checkout untouched.

The first paired development series in [the release record](evidence.md) overlapped other builds. Five subsequent series on `635692c` shared a dedicated dependency target. Their median and full range in seconds were as follows.

| Operation | Median | Range |
| --- | ---: | ---: |
| Initial build in a new tracked copy | 3.178 | 2.939–12.062 |
| Identical build | 0.211 | 0.210–0.214 |
| Private CLI change | 1.122 | 0.970–1.220 |
| Protocol signature and consumer | 1.305 | 1.278–1.689 |
| Check | 0.635 | 0.530–2.760 |
| Identical check | 0.323 | 0.209–0.368 |

Peak observed process-tree RSS was 691,109,888 bytes for the initial warm builds. The private and API changes reached 383,447,040 and 385,810,432 bytes respectively, including peak linker readings of 216,850,432 and 214,994,944 bytes. Each edit saw two to three positive polls at a 100 ms interval. The monitor can miss short-lived processes and count shared pages repeatedly. These are sampled occupancy estimates.

A separate run on `deec904` began with no target directory. The first build took 53.355 s. The repeat, private edit, protocol edit, check and repeated check took 0.320, 1.733, 1.404, 18.674 and 0.215 s. Building release in the edited scratch copy took 175.405 s. Debug and release peaked at 1,089,257,472 and 989,155,328 sampled tree bytes. Linker peaks were 209,178,624 and 72,638,464 bytes over 17 and 12 positive samples. This release measurement is separate from the distributed test archives.

Count unique package and version pairs including each root using `cargo tree --locked -p PACKAGE -e normal,build --format '{p}' --prefix none`. On Linux this gave core 27, protocol 15, store 49, minimal CLI 55, CLI with Powers 56, sync 215, Powers 51 or 63 with remote transport, publication and GitHub each 72 with HTTPS and self-host 66. The Wasm target for the browser contained 35. Cost and authority both favor leaving the optional provider out of the default CLI. No alternative compiler, linker or compiled cache was adopted. Additional platform, release and isolated component series are necessary before ratification.

### Clean development series

Five further independent copies each started with empty debug output and the same locked downloads. They used the [paired probe](../../tools/feedback.py) with the final release step omitted. The recorded heads at completion were `988368d` for three samples and `d56cb02` for two. The latter changed the Worker test harness and the lane selector. All Cargo inputs and compiled client sources were identical. The first sample overlapped a transfer trial. The maximum observed process tree was 1,120,284,672 bytes. Linker RSS peaked at 218,148,864 bytes on initial builds with 14 to 21 positive samples.

| Clean series, seconds | Median | Full range |
| --- | ---: | ---: |
| Debug build | 46.095 | 41.555–52.858 |
| Identical build | 0.213 | 0.207–0.327 |
| Private change | 1.100 | 0.965–1.404 |
| Public change and caller | 1.425 | 1.188–1.855 |
| Check | 17.451 | 16.268–22.538 |
| Identical check | 0.212 | 0.210–0.404 |

A separate disposable development series with `CARGO_PROFILE_DEV_DEBUG=line-tables-only` took 42.328 s clean, 0.210 s unchanged, 0.856 s after a private change and 1.327 s after the shared API change. Peak linker RSS was 106,029,056 bytes on the initial build. The clean duration fell inside the unmodified range. Retain the default diagnostic information until independent paired repeats, link maps and a debugging trial justify a change.

To reproduce, allow ample temporary storage and start with an empty dedicated target for the paired series. The full clean command includes release builds as well. Do not use a shared product target for mutation probes.

```sh
cargo fetch --locked
python3 tools/feedback.py --series 5 --warm-target .local/paired
python3 tools/feedback.py --series 5
```

## Continuous integration

The first result below is the contract job. Wall time runs from initial allocation through the final required job, including waits. Elapsed includes queue and workflow accounting. Total job seconds are additive before provider billing rules. Only dependency downloads are cached. See [individual run records](runs/README.md) for image versions, commands, expected failures and sampled memory.

| Run | Cache and result | Queue s | First s | Wall s | Elapsed s | Total job s |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [W0](https://github.com/Formo-la/Formola/actions/runs/50366540297) | Contracts passed | 3 | 8 | 8 | 12 | 8 |
| [Joined 1](https://github.com/Formo-la/Formola/actions/runs/50369511637) | Miss, failed Mac toolchain setup | 3 | 26 | 485 | 489 | 821 |
| [Joined 2](https://github.com/Formo-la/Formola/actions/runs/50370207371) | Partial and miss, failed writer expectation | 2 | 25 | 431 | 434 | 664 |
| [Joined 3](https://github.com/Formo-la/Formola/actions/runs/50370890710) | Hit and partial, passed | 3 | 26 | 552 | 556 | 1,015 |
| [Joined 4](https://github.com/Formo-la/Formola/actions/runs/50372979904) | Partial, passed | 3 | 21 | 506 | 509 | 995 |
| [Joined 5](https://github.com/Formo-la/Formola/actions/runs/50374165229) | Hit and partial, passed | 4 | 26 | 486 | 491 | 897 |

The two failed runs were rejected by the aggregate. Fixes separated the Mac toolchain from the runner's installation and distinguished lock timeout from a confirmed stale write. On the third run the Rust group took 514 s. Clippy, building the relay, testing the sync client and checking the age vectors accounted for 199.248 s of this. The next run reused the relay executable and native dependencies on the service runner. It retained the same standalone feature checks. Those four steps became three totaling 90.086 s, plus 0.211 s for formatting. Total elapsed time fell 47 s and allocation fell 20 s even with the added encrypted recovery path. Differences in cache condition and shared hosts preclude a precise attribution.

Independent review caught a selector omission after the Rust account and publication examples joined the Worker suite. Core and store changes must now reach both drivers. Tests cover those edges and keep protocol-only changes off the Worker runner. The integration check also enumerated all 512 subsets of nine lanes. Each selected lane had one execution group. The daily advisory schedule and weekly full stress path remain separate. The known M failure is a real expected hold on the latter. No scheduled run or 30-run performance history was available at handoff. Keep the initial 90 s feedback, 8 min hit, 14 min miss, 25 runner-minute hit and 40 min scheduled targets open. No reference qualification follows from these private runs.

The last full run produced a contract result after 26 s and finished in 486 s of wall time, six seconds above the full-hit target. Services had a partial restore. Other groups hit their download keys. Total allocation was 14 min 57 s before billing adjustments. The slowest job combined Worker and sync validation. The peak is the largest process-tree RSS sampled by the command monitor within each job. Setup tools and other runner processes are outside the sample.

| Job | Runner image | Time, s | Observed commands | Peak sampled RSS, MiB |
| --- | --- | ---: | ---: | ---: |
| services | ubuntu-24.04 20261129.29.1 | 449 | 38 | 1431.3 |
| mac | macos-15-arm64 20261215.0602.1 | 46 | 3 | 932.3 |
| rust | ubuntu-24.04 20261129.29.1 | 235 | 24 | 1257.6 |
| web | ubuntu-24.04 20261129.29.1 | 135 | 8 | 1569.6 |

Replaying the four downloaded evidence groups verified nine selected lanes against the tested revision. Independent negative controls removed a group, changed the expected commit, damaged a file, inserted an unexpected exit with a new valid hash and duplicated a lane. All five were rejected. The [measurement index](runs/README.md) preserves the original group manifests, observed writer outcomes and archive hashes. Check the recorded run locally with the following commands. It had every lane but `journeys`, which came later.

```sh
(cd docs/systems/runs && sha256sum --check SHA256SUMS)
PYTHONPATH=tools python3 - <<'PY'
from pathlib import Path
from check import LANES
from required import verify
verify(Path("docs/systems/runs"), LANES - {"journeys"}, "d56cb028f810d19a5271f54a7172cff79f7857f6")
PY
```

### Internal downloads

These private Actions artifacts expire after 14 days. The download is a ZIP. Compare the inner tarball against the digest below, then unpack to a fresh private directory and run `sha256sum --check SHA256SUMS`. The [build guide](README.md) remains usable after expiry. These are unsigned Linux test inputs.

| Download | Executable bytes | Tarball bytes | Tarball SHA-256 |
| --- | ---: | ---: | --- |
| [formola-self-host](https://github.com/Formo-la/Formola/actions/runs/50374165229/artifacts/17261997231) | 3,591,264 | 1,810,288 | `5266484272e1afbdaa38e330279b7158ff1cc4b8a9fc78a434ee59d95c196ade` |
| [formola](https://github.com/Formo-la/Formola/actions/runs/50374165229/artifacts/17262070817) | 4,169,744 | 2,031,520 | `535e930d38a81cc90ffff38085d47ccd82eaf889a845a796c34aa431dfbb9334` |

The integration owner downloaded the packages from joined runs 3 and 5. Each ZIP matched GitHub's artifact digest. The tarballs and executables matched the job reports. Both inner tarballs also matched byte for byte across the two runs. All 110 CLI and 117 self-host entries matched the internal checksums. The contracts and instructions matched source. The example in the packaged CLI guide and the isolated relay probe both ran against unpacked executables under temporary homes.

### Limits for the next session

Proceed with **headless development and interface integration on disposable data**. Start with the [surface guide](README.md), [sample](../../crates/formola-store/fixtures/core-v2.jsonl) and [public local contract](../../contracts/local/v2/README.md). Read the [release holds](evidence.md) before changing advertised behavior. Preserve the source pin while testing. Use one host adapter per surface and keep every business decision in Rust. Record a new independent headless comparison on each affected interface. Keep the renderer review before a production shell and the first joined terminal proof before any claim of a complete experience.

| Boundary | Available now | Evidence or implementation still needed |
| --- | --- | --- |
| Offline engine | Embedded library, SQLite store, CLI, stdio helper, receipts and recovery on synthetic fixtures | Bound hydration and search work, then repeat M, L, reference cold starts and sustained mixed stress without changing thresholds. |
| Apple and browser hosts | Swift package with unsigned child tests, Wasm and Effect browser client with local IndexedDB | Signed helper selection, real application lifecycle, assistive technology, browser matrix, origin security, supported-device storage and full-route latency. The private image probe only verifies a synthetic projection. |
| Agent and repository access | Isolated machine peers, controller and local repository fixtures | OpenCode cold discovery remains unreliable. Hold platform credential stores, installed process and network confinement, real installation, posting and model access. |
| Private sync and accounts | Encrypted local device pair, local Workers with simulated identity and verified owner recovery, operator-managed self-host trial | Trusted platform protector and restore continuity, independent protocol implementation and cryptographic review, hosted invitation and mailbox integration in a native client, browser enrollment, transfer limits and separately authorized provider drills. |
| Sharing | Separate consent client, isolated Worker publication and withdrawal, operator removal and badge checks | Production renderer and metadata, delivery and trust of real recipients, provider retention, moderation, deletion and operational verification. |

No live capability was enabled. No hosted slot may be sold or promised from the simulation. There is no distribution approval, signed release, installed terminal experience, marketing site or completed visual surface. Neither a successful integration run nor a sample workspace grants a new recipient access. Follow the [recovery and rollback instructions](evidence.md) if the next comparison finds a regression.
