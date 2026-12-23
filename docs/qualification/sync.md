# Encrypted replication qualification

**Hold real enrollment.** All six ordinary trials of the corrected integrated build verified both copies in 1.542 to 1.883 seconds. The largest encrypted transfer used 96,207 bytes each way, 2,097 below the provisional ceiling. These local observations leave the reference-device target open. The [native replica](../../crates/formola-sync/README.md) runs against an own server and against Formola's account and relay Workers in a local runtime. The Mac app offers it in development builds as a preview for test workspaces, under [decision 54](../genesis/decisions.md). A protected vault on a signed build, independent cryptographic interoperability and the [release review](../genesis/replication.md) remain outstanding.

W8 reviewed `fd4e1fcf1cb9074270fff9e1212dea0a56473bf3` under Genesis 3.0.0 and Bible 4.0.0 at `2f8ce11cd1853f8b848bcc50eb3c79074b17eb61`. Changes cover [formola-sync](../../crates/formola-sync/src/lib.rs), [the authenticated content contract](../../contracts/sync/README.md) and this report. The integration owner coordinates W1, W2 and W9 to W13. Only generated data, disposable local files, an isolated Worker harness and loopback connections are in scope. No user account, provider, enrollment or deployment was used.

## Trace the evidence

Statuses apply to the full requirement. A reproduced branch does not establish the whole release gate. The [cross-process tests](../../crates/formola-sync/src/e2e.rs) use a real self-host executable. [Account denial controls](../../crates/formola-sync/src/accounts/tests.rs) use a serialized test boundary. The external sign-in provider remains simulated.

| Requirement | Finding and evidence | Remaining coverage |
| --- | --- | --- |
| SY-01, F-03, H-02, H-06, H-09, I-04, I-05 | Partial. The [trigger scheduler](../../crates/formola-sync/src/schedule.rs) coalesces writes, focus, reconnect and throttle with no idle task. [Device](../../crates/formola-sync/src/device.rs) enforces local pause, sign-out, explicit override and origin checks. Loopback interrupts publication and keeps edits during pause and removal. | The Mac owns cancellation and the foreground runner, and [both schedulers run the same cases](../../contracts/sync/triggers.json). [Its journeys](../../apps/mac/Tests/ModelTests/SyncJourneyTests.swift) work offline, pause, stop and quit in the middle. No signed vault, complete quota scheduler, ten-minute instrumented idle trace or person's review of consent and receipts. |
| SY-02, DATA-08, I-01, T-09, T-18 | Verified for causal field alternatives in the tested schedules, partial across integrations. [The stream](../../crates/formola-sync/src/stream.rs) authenticates sender, sequence, entity order, operation identity and batch before [Rust replay](../../crates/formola-core/src/replication.rs). Two title edits converge with the same observed tags and one alternative. Both grouped codecs are exercised. | W1 owns candidate semantics. Cross-provider outcome permutations, automatic provider effects across cuts and exhaustive rebase schedules remain unqualified. |
| SY-03, PERF-04, H-08 | Partial. [Wire checks](../../crates/formola-sync/src/wire.rs) exercise the frozen service bytes. New groups use [versioned packed changes](../../contracts/sync/change.json), retaining MLS authentication per frame. An independent fixed event and a real 100-edit transfer check bytes. | HTTPS needs a certificate the computer trusts, for the exact pinned address, and [follows no redirect](../../crates/formola-sync/src/secure.rs). That is tested on one machine, never against a deployed server. Full capacity, arbitrary client interoperability and long-tail cleanup timing remain open. |
| SY-04, DATA-04, API-03, SE-04 | Partial. A competing reservation consumes the previous head and burns the skipped positions. An accepted append with a lost local receipt is recovered from the exact echo. Regression tests interrupt protected writes and the handshake, then reopen and reconcile. | The durable anchor and SQLite are independent stores. A crash between their writes can require pairing again. No claim of every crash point or resistance to a full installation rollback. |
| SY-05, DATA-07, E-04, T-11 | Partial. [Owner protocol](../../crates/formola-sync/src/checkpoint.rs) checks head and persists pending, accepted and sealed phases. Reopen through a cut, reject unreviewed pending work, rebase after review, enforce grace and preserve a late restore. [Edits that arrive after a cut](../../crates/formola-sync/src/e2e/cuts.rs) keep both values, and [Trash](../../crates/formola-sync/src/e2e/trash.rs) waits for two clocks. | Downloads buffer a bounded archive and restart on interruption. No durable resumable staging. [Adoption](../../crates/formola-sync/src/exchange.rs) replays the whole queue in order and asks before it sends any of it to new recipients. Large recovery, 32 MiB staging pressure and all cleanup schedules remain unqualified. |
| SY-06, H-03, H-04, B-03, T-05 | Partial. [Pairing](../../crates/formola-sync/src/pairing.rs) uses pinned TLS 1.3 and an exporter. [Provider tests](../../crates/formola-sync/src/tests.rs) check wrong pin, wrong comparison, a first message without proof of the code, duplicate TLS records, Welcome substitution, replay and removal. [Recovery](../../crates/formola-sync/src/recovery.rs) verifies dual-recipient age and a pinned ESP256 descriptor. Recovery fork lacks sender authority. | Development builds keep their anchors in one login-keychain item, [tested on macOS](../../apps/mac/Tests/SessionTests/DevelopmentCustodyTests.swift). The protected store of a signed build has never run. The camera reader is tested on a picture of a code. No human comparison evidence. No second MLS client or independent review of erasure, lifetime, downgrade and identity policies. |
| SY-07, PRIV-01, PRIV-03 to PRIV-05, P-02 | Partial. Loopback tests refuse incompatible discovery before credentials, inspect relay data for four synthetic plaintexts and reject stale local state. [Documented trust boundary](../../crates/formola-sync/README.md) includes metadata, rollback, endpoint exposure and recovery limits. | Canary absence cannot establish absence of all disclosures. Browser delivery, provider logs, host diagnostics, secret custody, swap and backups need separate verification. |
| SY-08, CLM-01, CL04, CL11, CL18 to CL20 | Blocked for release. Required independent review and platform evidence are unavailable. | Keep browser enrollment disabled and make no production encryption, forward secrecy, recovery, self-host portability or delivery claims. The engineering gaps above remain separate. |
| HOST-07, S8-G07, S8-U03 | Partial. [Account adapter](../../crates/formola-sync/src/accounts.rs) checks challenge, expiry, identity, session and explicit activation. The local Worker fixture follows reservation, encrypted publication, authorized archive read and recovery fork. [Nine journeys](../../crates/formola-sync/tests/worker/hosted.rs) take the real worker process through sign-in, a second device, a second person, removal, sign-out, a full account, lost answers, recovery and closure on the same Workers. | Provider consent and token disposal against a real account and supported-platform rollout are unverified. A lost owner has no way to free their place before the operator's route in W12 exists. |
| RS-01, RS-02, QA-02 | Partial. The external [account consumer](../../crates/formola-sync/examples/account_fixture.rs) uses the public API. The crate forbids unsafe code. The tests exercise expiry, bounds, replay, cancellation and a rejected local write. Failures prior to the corrections are listed below. | No complete optimized-client or foreign-provider error matrix. Third-party cryptographic and platform code needs separate review. |
| RS-04, RS-05, PERF-05, PERF-06 | Partial. The pinned stable Rust toolchain ran locked offline builds. A cold single-job test build of the instrumented baseline with dev symbols off took 36 min 27 s under contention. No compiler or linker change proposed. | This was a development diagnostic. It cannot establish default-profile feedback or isolated CI timings. The build owner measures the integrated gates. |
| PERF-03, QA-06 | Partial. The [scheduler](../../crates/formola-sync/src/schedule.rs) has no thread, timer or network authority. The measurements below include the relay and confirmation reads. | Full product idle, debounce, wakeups and reference-device tails remain unmeasured. |
| ARC-06, SE-05, SE-08, QA-05, QA-07, RS-03 | Implemented and verified for local profile framing. The Rust domain owns authorization and edits. Cross-process tests use the operator HTTP boundary and the Worker harness separately. Legacy and Packed readers have independent positive and deliberately incompatible samples. | This is a private, experimental protocol. Protocol review by other implementations remains open. No new dependency or mandatory local process. |

## Findings and correction

* Each entity used a separate MLS ciphertext carrying repeated JSON identifiers, envelope and stamp fields. The [new profile](../../contracts/sync/README.md) uses up to 32 events per authenticated frame. Five UUIDs use binary strings in each event. Each encrypted frame repeats its full logical stamp. SHA-256 now consumes length-prefixed event bytes incrementally. Sending borrows pending frames, avoiding a page clone. Commitment still requires a complete contiguous receipt or exact self echo. Only fresh groups use this profile. Never rewrite existing reservations or advance a legacy group implicitly.
* The old cut reader compared only the current device to the domain roster. It now validates all person, writer, owner and slot bindings, the serial bound, stamp structure and the packed deletion ledger. Recovery rejects duplicate frame identities and oversized parts. New cuts record the Owner's first verified deletion times.
* A restore issued between preparing a purge and installing the accepted cut could survive locally while losing its base for replay. Recheck the local outbox and domain head when applying the cut. If work is pending defer the purge. A writer racing that check invalidates the transaction. The loopback test restores precisely at this boundary.
* The account adapter could submit a reservation before rejecting a sample or already enrolled local workspace, and accept a login reply received after expiry. Reject these requests locally, discard late identity replies and report a late confirmation as an uncertain remote effect. A combined sign-out unlinks the local device before attempting remote invalidation. Stale recovery sessions stop before the first lookup.
* Self-host and account mailbox transports use different contracts. The account adapter previously stopped at invitation consumption. The new [JSON adapter](../../crates/formola-sync/src/accounts/mailbox.rs) authenticates the Owner on invitation, pins the intended alias, checks the observed transcript prefix and forwards only the TLS library's output. A lost send blocks that attempt. The host must discard it and abort if possible. The optional Worker fixture first ran with a mistaken extra receive in the harness at request 26. The TLS recipient had already processed the Owner's confirmation and was sending its own. The corrected fixture verifies the exact flight order and retains every existing account and binary check.
* The service sees the owner session and device proof, intended account, invitation reference, versions, aliases, opaque slots, mailbox timing and size. Keep plaintext issues, the independent full comparison pin, MLS state and recovery secrets out of the account channel. A service denial does not establish deletion on another device. The Rust host, account boundary and local storage adapter are trusted. File ownership and direct embedded access can expose or alter the plaintext database. Neither a remote account session nor a relay bearer is an operating-system sandbox. The protector is a separate trust requirement.

### Reproduce the controls

Run `python3 tools/check.py` first. Use the exact [native test commands](../../crates/formola-sync/README.md) with `--include-ignored` and a local self-host binary. Run the pinned age vectors. From staging builds of all three Workers, run the account fixture with `--account-pairing`. The optional check uses the same signed-in account for a second device. It stops after both word comparisons and aborts without admission. The separate self-host test completes a second-person admission and removal. [The hosted journeys](../../crates/formola-sync/tests/worker/hosted.rs) complete both through the account and relay Workers.

The baseline archive also ran the three new tests in isolation with just their test helpers transplanted. Each failed once with no successful case in the filtered run. `reject_ineligible_reservations_before_any_remote_call` missed the sample's local denial. `identity_reply_after_expiry_stays_unconfirmed` missed the expected expiration at the second poll. `pending_restore_after_cut_preparation_survives_publication` returned `Domain("absent")` during replay. These are negative controls, separate from the throughput series.

With the corrections, `cargo test --locked -p formola-sync -- --include-ignored --test-threads=1` passed all 27 tests in 49.70 s on the detached generation 2 store. The first full trial had 26 successes. The newly introduced mock directory lacked the three mailbox endpoints, so it stopped before the mutation check. The [corrected fake](../../crates/formola-sync/src/accounts/tests.rs) now validates request identity and sequence, mutates an observed payload and verifies cancellation and abort. This changes test code only, in `a27eb789acae9436ff00228a44f49e7a61a1721b`. Both temporary instrumented Packed builds included that test change. The intermediate Joined build passed the same 27 tests in 41.12 s, separating the extra `catch_up` measurement from the correctness run. On an unmodified checkout of `4535b07` the integration owner ran all 27 in 34.21 s and passed `cargo clippy --locked -p formola-sync -p formola-store -p formola-core --all-targets -- -D warnings`.

The locked age 0.13.0 binary hybrid vector subset gave three matching plaintexts and fourteen rejections. The staging account integration passed twice with the freshly built client fixture, first against the earlier local staging bundle and again after malformed-frame enforcement. The Rust fixture executable SHA-256 was `ace16edc6663a29f489f37dbb08814c85b89f32a4cfea74ae64f299d61b3e515`. No account or secret values were retained. Independent feature review, `cargo fmt -p formola-sync -- --check` and a direct warnings-as-errors Clippy diagnostic on the test crate using prior cached libraries supplement the locked build.

The fixed public encoding in [change.json](../../contracts/sync/change.json) was computed independently using Python UUID bytes, hand-assembled definite-length CBOR and hashlib SHA-256 over the prefixed event. `independent_change_encodings_and_negative_controls` checks the exact legacy JSON, packed event, digest and encrypted-content plaintext. It rejects every truncated payload, incompatible version, nonminimal zero, trailing content and a 33-event frame. `encrypted_delta_budget_includes_existing_body` seals 100 synthetic updates with 640-byte bodies using the MLS provider, checks exactly four ciphertexts and 100 logical steps, and enforces 98,304 bytes without timing noise in regular tests. This bounded test is separate from the relay measurement.

A deliberate regression confirmed the byte guard. In another disposable `a27eb78` archive, add `serde_bytes::Bytes::new(&[0; 2048])` as one extra final tuple element in Packed `payload`. Build the test crate and select only `encrypted_delta_budget_includes_existing_body`. The direct Rust diagnostic linked cached dependencies. The four-frame and 100-step checks still passed, then the byte assertion reported 104,517 encrypted bytes, exit 101. The checked-in payload has no padding element.

On this checkout `cargo tree --locked -p formola-sync -e features` selected mls-rs 0.58.1 std and private_message, with hex enabled. It excluded prior_epoch and out_of_order. The [provider](../../crates/formola-sync/src/mls.rs) fixes group suite 2 and encrypted handshakes. `cargo tree --locked -i formola-sync --workspace` listed only the crate itself. Counting unique packages including the root with `cargo tree --locked -p formola-sync` gives 203 with `-e normal` and 215 with `-e normal,build`. The pinned serde_json graph uses default and std. Consumers must preserve lexical map order and rerun the vectors after feature unification. There is no new third-party input or local command dependency. These are graph observations for Linux, without platform or license certification.

## Measure the ordinary transfer

Use the [packet tap and workload](../systems/sync-probe.md) from the original review. Archive each revision into a new temporary checkout and append the tap to its *temporary* test source. Leave the original tap intact for the baseline. For Packed only, replace `position: 100,` with `position: 4,` because the expected final relay position is a frame count. Keep the initial 100 pending operations, generation 2, both empty outboxes and all 200 body comparisons. Do not exclude verification latency. The archived tap SHA-256 is `04351131700ffd188155cd9b83728b94920c9e192261e154d78e399e1a59b9e0`. The one-line adaptation is `01c4c8db0b78460f0c3593920f19dbd8e6fb134b2efc51e532245dd82708b13f`.

Debian 13 x86_64, Linux 6.18.64, Rust and Cargo 1.100.1, rustfmt 1.11.0-stable, Clippy 0.1.100, Intel Xeon Platinum 8573C, four shared CPU equivalents, 16 GiB limit and 3 to 9 GiB free disk. One build job, dev debug symbols disabled, offline locked dependencies. CPU, wall time and disk were shared with several other qualification builds. Reference hardware, power isolation, TCP transport timing and operator infrastructure are unavailable. Each trial starts fresh owner and guest workspaces on one host with the [version 1 S generator](../../crates/formola-store/examples/store_perf.rs), seed 41 and fixture SHA-256 `6d295bb306a1d9c40e22c2dbb4f199a32f727c9d9d6a1d222c0a43f68cb3e7a1`. An independent Python generator hashed sorted compact JSON rows with one newline each and matched the digest. A release local self-host serves both unoptimized participants. The release seed program must match the storage generation. The relay binary SHA-256 is `9dfc1e3eec3f33ce471a9781328af6ed2405c5d38e6a558c854c474e69e0c6d0`. The generation 2 seed binary is `5f4347dc22de2f69d7835ebad0b985bed023b82877c1badce79458e7f4d55c37`. The intermediate generation 3 seed binary is `ccab9c5821ca0e94acb3e2e23186c3bd5002f5fab97c86818c577fac115089fa`. The last generation 3 generator is `98518ed531b067be9ddfbfc37f8264344c54e521044b10dc7a0680602f26f69a`.

The first baseline invocation failed the seed process status check before enrollment. The shared executable had moved to generation 3 while the baseline was building. Rebuilding the generation 2 generator from the original commit fixed setup. All three generator binaries matched the independently computed S digest on separate fresh workspaces. No transfer bytes or times were obtained from the incompatible run.

The original reader and writer are from `fd4e1fc`. The Packed build on the same generation 2 store is `aea77a9f8fc248e540f64b143c8793c8c2b0c974`. The intermediate Joined generation 3 build is `ab183d02dcad1ab9cf9b3914cfd63c803ce98a15`. Current repeats the work after the store correction at `4535b07ecfed225f4d2d52bfa11801e788ab2d27`. The relay sees the same routes and outer envelope throughout. A loopback HTTP/1.1 bridge adds 40 ms per leg and message serialization at 10,000,000 bits/s. It counts application and HTTP bytes, excluding TCP, IP and transport TLS overhead. Reconnect runs the Owner immediately and the recipient receives a focus signal as soon as the Owner is current. Each body is replaced with a distinct 128-byte ASCII value or extended from 512 to 640 bytes. Verify all fields after both clients reach generation 2 with no pending operations. This relay generation is independent of local database format.

The probe executables use these SHA-256 digests.

| Build | Instrumented participant |
| --- | --- |
| Original | `a78e8a3cacdd2c2ac6bf092ae6f6df137a2fb4a3765d7770cb13e5dec68031b5` |
| Packed | `98e40821a2cf309309eb17593ac4638bc8a077a72f11ae3cf89e765ff0ad787a` |
| Joined | `88d0cd4a507facc440c939a22d3aabb64c934c459e2d2f3958bfd062972bff24` |
| Current | `45932d6593711d9cc46768f311969a5674a4465f853c0ddb6ac4a276df8acb66` |

### Process cost

A separate append run samples both participants and the bridge in the Rust test process, plus its release relay and release generator children. Start the executable in an isolated process group. Every 100 ms plus collection and scheduler delay, sum proportional set size (PSS) in `/proc/PID/smaps_rollup` over the group. Also sample `VmHWM` from process status. Use the change in child user plus system time from `getrusage` after reaping the test process. No compiler, monitor, other jobs or unrelated services are included. The initial monitor used the unavailable task children file on this kernel and saw only the test process. The replacement monitor required all three roles before accepting a run.

| Build | Samples | Peak group PSS KiB | Anonymous / file KiB at peak | Participant / relay / generator RSS high water KiB | Group CPU s | Wall s | Verified µs | Encrypted bytes each way |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original | 314 | 41,768 | 23,036 / 18,732 | 38,188 / 5,308 / 11,788 | 10.964 | 43.309 | 12,049,567 | 156,710 |
| Packed | 241 | 41,318 | 22,524 / 18,794 | 37,924 / 5,172 / 10,196 | 9.870 | 35.641 | 11,269,318 | 96,207 |
| Joined | 535 | 38,072 | 18,720 / 19,352 | 34,556 / 5,372 / 6,116 | 34.310 | 73.673 | 12,048,361 | 96,203 |
| Current | 96 | 35,963 | 16,508 / 19,455 | 32,548 / 5,344 / 6,264 | 5.584 | 10.365 | 1,891,820 | 96,201 |

Group CPU and wall include constructing and editing both workspaces, checkpointing, pairing, synchronization and teardown. All four PSS peaks were in the ordinary transfer. High-water values can include shared pages and must not be added. PSS does not include all filesystem cache or guarantee capture of short-lived subprocesses. No dedicated charged cgroup, energy or reference device was available.

The intermediate Joined run exposed a whole-run CPU increase. In `ab183d0` the [store write path](../../crates/formola-store/src/lib.rs) falls back to full state loading and persistence for enrolled local edits. The page editor explicitly excludes a sync record and shared state. This affects the 100 offline edits, outside the timed delta. The [replica transaction](../../crates/formola-store/src/sync.rs) also verifies, loads and writes the state for each sender acknowledgment and receiver page inside the delta. A narrower durable outbox acknowledgment would still need the exact queue prefix, generation fence, anchor and receipt. These observations identify repeated work. They do not isolate causal CPU shares between store versions.

After review the integration owner changed the store in `4535b07`. Incremental edits in `crates/formola-store/src/pages.rs` now use the same domain reducer for enrolled workspaces and copy the accepted event bytes into the outbox in the write transaction. The [sender](../../crates/formola-sync/src/device.rs) invokes the narrow prefix acknowledgment only for verified receipts with no incoming edits. The store still checks consistency, generation, sealed version and exact prefix before commit. [Store controls](../../crates/formola-store/src/tests.rs) require a reordered, partially stale or 65-operation acknowledgment to fail without consuming the queue. The receiver still needs the full transaction. The last run used 5.584 CPU seconds across all phases, down from the 34.310 second intermediate result. This is one diagnostic per build, including the release generator and varying CPU contention.

### Count the whole exchange

Each successful trial used 30 setup calls. A head read before activation returned 403. An initial empty mailbox read returned 404. The six delta calls were head, append twice, head and read twice, all successful without retries. The table separates ciphertext alone, bodies including the service envelope and entire HTTP messages including headers. Setup payload totals include opaque pairing and transition traffic. Self-host ticket issuance runs through the local operator executable outside HTTP. The setup traffic is additional to each ordinary transfer.

Trial 0 records initial generation 2 diagnostics. Rounds 1 and 3 ran Original, Packed and Joined in order. Round 2 reversed that order. As the host became quieter, round 4 repeated Original then Packed and round 5 reversed that pair. Each build replaced and then appended on separate fresh installations. Current ran separately with a matching rebuilt generation 3 generator. The process runs above are separate observations. Times include confirmation of both copies of all 100 fields. Byte ranges include every completed ordinary trial below.

The one-minute Linux load average at launch ranged from 6.62 to 12.80 for rounds 0 to 3, from 3.07 to 3.87 for rounds 4 and 5 and from 2.73 to 3.28 for Current. Earlier trials overlapped builds, storage work and the process diagnostic. Use the series to compare transfer bytes. Different CPU contention precludes a controlled wall-time speedup estimate.

| Build and update | Encrypted bytes each way | Request / response body bytes | HTTP request / response bytes |
| --- | ---: | ---: | ---: |
| Original, replace | 105,333–105,708 | 119,363–119,738 / 132,249–132,624 | 120,781–121,156 / 133,107–133,482 |
| Original, append | 156,718–157,023 | 170,748–171,053 / 183,634–183,939 | 172,167–172,472 / 184,493–184,798 |
| Packed, replace | 44,892–44,893 | 46,443–46,444 / 46,846–46,847 | 47,861–47,862 / 47,702–47,703 |
| Packed, append | 96,202–96,206 | 97,753–97,757 / 98,156–98,160 | 99,171–99,175 / 99,012–99,016 |
| Joined, replace | 44,892–44,894 | 46,443–46,445 / 46,846–46,848 | 47,861–47,863 / 47,702–47,704 |
| Joined, append | 96,203–96,206 | 97,754–97,757 / 98,157–98,160 | 99,172–99,175 / 99,013–99,016 |
| Current, replace | 44,893–44,894 | 46,444–46,445 / 46,847–46,848 | 47,862–47,863 / 47,703–47,704 |
| Current, append | 96,205–96,207 | 97,756–97,758 / 98,159–98,161 | 99,174–99,176 / 99,015–99,017 |

| Build | Setup payloads sent / received | Setup request / response bodies | Setup HTTP request / response |
| --- | ---: | ---: | ---: |
| Original | 307,129–307,297 / 156,171–156,286 | 313,468–313,636 / 160,764–160,879 | 320,745–320,913 / 165,017–165,132 |
| Packed | 307,170–307,287 / 156,177–156,295 | 313,509–313,626 / 160,770–160,888 | 320,786–320,903 / 165,023–165,141 |
| Joined | 307,103–307,342 / 156,174–156,290 | 313,442–313,681 / 160,767–160,883 | 320,719–320,958 / 165,020–165,136 |
| Current | 307,126–307,283 / 156,177–156,227 | 313,465–313,622 / 160,770–160,820 | 320,742–320,899 / 165,023–165,073 |

| Trial | Sender current, µs | Peer current, µs | Both verified, µs | Encrypted bytes each way |
| --- | ---: | ---: | ---: | ---: |
| Original replace 0 | 6,807,716 | 10,351,535 | 11,512,740 | 105,616 |
| Original replace 1 | 5,332,531 | 8,661,475 | 10,040,243 | 105,708 |
| Original replace 2 | 7,165,195 | 9,454,813 | 10,195,092 | 105,560 |
| Original replace 3 | 3,765,818 | 5,559,367 | 6,359,848 | 105,426 |
| Original replace 4 | 1,424,488 | 2,097,197 | 2,317,858 | 105,333 |
| Original replace 5 | 2,221,789 | 3,128,559 | 3,419,082 | 105,500 |
| Original append 0 | 6,388,945 | 9,615,674 | 11,104,362 | 156,773 |
| Original append 1 | 5,589,348 | 9,268,972 | 10,346,654 | 157,023 |
| Original append 2 | 9,017,401 | 12,618,389 | 14,280,394 | 156,898 |
| Original append 3 | 4,387,859 | 7,316,179 | 10,312,605 | 156,718 |
| Original append 4 | 1,471,642 | 2,245,484 | 2,488,278 | 156,804 |
| Original append 5 | 1,752,117 | 2,662,279 | 2,957,484 | 156,726 |
| Packed replace 0 | 3,045,108 | 4,425,861 | 5,083,468 | 44,893 |
| Packed replace 1 | 3,572,832 | 5,192,011 | 6,085,954 | 44,892 |
| Packed replace 2 | 5,549,973 | 6,476,481 | 7,541,465 | 44,892 |
| Packed replace 3 | 2,590,857 | 4,786,408 | 6,069,097 | 44,892 |
| Packed replace 4 | 1,252,407 | 1,828,373 | 2,182,144 | 44,893 |
| Packed replace 5 | 1,776,116 | 2,526,912 | 2,945,662 | 44,893 |
| Packed append 0 | 2,746,857 | 3,961,915 | 4,655,499 | 96,205 |
| Packed append 1 | 4,701,995 | 7,048,954 | 7,459,542 | 96,202 |
| Packed append 2 | 5,193,042 | 7,410,408 | 8,582,038 | 96,206 |
| Packed append 3 | 6,130,272 | 8,112,323 | 9,516,228 | 96,205 |
| Packed append 4 | 1,633,402 | 2,449,679 | 3,042,419 | 96,204 |
| Packed append 5 | 2,775,430 | 3,893,139 | 4,386,177 | 96,205 |
| Joined replace 1 | 5,381,310 | 7,341,451 | 8,374,082 | 44,894 |
| Joined replace 2 | 6,130,432 | 8,816,821 | 10,011,152 | 44,893 |
| Joined replace 3 | 5,740,640 | 8,047,432 | 8,759,673 | 44,892 |
| Joined append 1 | 11,288,191 | 14,970,758 | 16,888,218 | 96,206 |
| Joined append 2 | 4,537,494 | 6,537,000 | 8,194,440 | 96,203 |
| Joined append 3 | 3,392,596 | 4,765,643 | 5,246,583 | 96,206 |
| Current replace 1 | 765,170 | 1,337,316 | 1,541,906 | 44,893 |
| Current replace 2 | 769,093 | 1,383,081 | 1,693,006 | 44,893 |
| Current replace 3 | 663,286 | 1,245,740 | 1,583,624 | 44,894 |
| Current append 1 | 708,570 | 1,458,871 | 1,825,743 | 96,205 |
| Current append 2 | 946,328 | 1,641,053 | 1,882,938 | 96,207 |
| Current append 3 | 724,944 | 1,394,621 | 1,607,285 | 96,206 |

### What the results establish

All 36 ordinary runs matched 200 fields across the two devices, emptied both outboxes and reached the expected head. All 12 Original runs exceeded 98,304 encrypted bytes in each direction. Every Packed, Joined and Current run was below that ceiling. Relative to 12,800 new value bytes, Original encrypted 8.23 to 8.26 times as much for replacements and 12.24 to 12.27 times as much for appends. Current used 3.51 and 7.52 times as much respectively. Appending still transfers the whole 640-byte field. Even the smallest original payload compared with the largest Current one saves over 57% on replacements and over 38% on appends. Whole HTTP traffic still exceeds 96 KiB each way on appends.

Only three of twelve Original trials, two of twelve Packed trials and none of the six intermediate Joined trials completed verification in three seconds. All six Current trials met that provisional duration here. The test has immediate triggers and same-host participants. No supported hardware pair, interactive display, debounce interval, loss, long-tail distribution or p95 qualification follows. These figures price the S workload only. Checkpoint and queue limits remain separate.
