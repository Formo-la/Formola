# Account, relay and publication qualification

Keep admission and public writes closed. Local tests cover the [v1 protocol](../../contracts/hosted/README.md), Linux self-host server and three staging Workers. No OAuth registration, live service, deployed object, public data or enrollment was used. The service reviewer worked from `fd4e1fcf1cb9074270fff9e1212dea0a56473bf3` in an isolated checkout under Genesis 3.0.0 and Bible 4.0.0 at `2f8ce11cd1853f8b848bcc50eb3c79074b17eb61`. The integration owner holds release authority.

## Trace the requirements

| Requirement | Evidence and current scope | Remaining acceptance |
| --- | --- | --- |
| W9, F-03, HOST-01, SY-01, SY-07, SY-08, H-06, P-02 | Partial. The server has no idle client connection or issue command route. `services/relay/account-fixture.mjs` checks a canary across a synthetic Rust exchange. Opaque transport vectors only check framing. | Client trigger and offline checks belong to W8. A server cannot validate arbitrary ciphertext. Independent protocol, custody, browser and release reviews remain open. |
| W9, F-04, HOST-02, H-05, T-15, ARC-06, SE-01, SE-08, QA-07, RS-01 to RS-03 | Local transport verified. `services/self-host/src/lib.rs` owns parsing, receipts, authority and cuts. `native.rs` and `wasm.rs` supply transactional adapters. Both use `contracts/hosted/relay.json`. The Linux probe independently sends `mailbox.json`, races competing writers, restarts and opens the backup. | Operator TLS, source distribution rights, migration between endpoints and installation on supported hardware remain unverified. |
| SY-03 to SY-05, H-08, SE-03 to SE-05, PRIV-03, QA-02, QA-05 | Local cases verified in `services/self-host/tests/transactions.rs` and `services/relay/integration.mjs`. Tests exercise wrong generations, exact receipts, failed SQL writes, bounded stage restart, removal and recovery filtering. | Full tail churn, every interruption point and retained ring rollover need more coverage. Archive validity belongs to W8. |
| HOST-03, O-04, T-10, PERF-04, QA-06 | Partial. `services/capacity.py` recomputes the three scenarios. `quota.rs` debits the transactional pools, including publication permits. `services/accounts/src/index.ts` counts reservations and checks capacity before and after sign-in. | No provider meter reconciliation, ingress enforcement or automatic shared-meter pressure feed. The 19-slot local ceiling alone cannot guarantee free operation. |
| F-06, W6, HOST-04, HOST-05, TS-01 to TS-10, PRIV-01 to PRIV-05, PERF-01, PERF-05, PERF-06 | Local builds and controls only. `services/boundary.ts` supplies the platform Layer, scoped reader, deadline, typed rejection, logger replacement and exit handling. Service entry points inject object and Worker bindings. OAuth polling and token disposal compose Effects in `services/accounts/src/auth.ts`. Synchronous SQL callbacks throw to roll back. `services/verify.py` checks generated configuration and negative diagnostics. | Live bindings, provider retention, deployed telemetry defaults, production timing and alerting remain unverified. Aggregate CI and installation budgets require the integrated revision. |
| HOST-06, H-04, SE-04, SE-05 | Partial. Self-host backup restores through SQLite's online backup API. The unknown state format blocks operator and mailbox operations. The server guide requires offline reconciliation. | No automatic safe rollback from stale backups. Verify current withdrawals, memberships and generation floors independently before reconnecting. |
| W12, HOST-07, SY-06, H-01, H-03, H-09, T-03, COPY-02 | Partial. `services/accounts/src/auth.ts`, `auth.test.ts` and `src/index.ts` bind identity, login, reservations and mailbox access. Hosted sessions do not grant decryption keys. GitHub responses are synthetic. | Actual provider consent, registered callback, browser-origin delivery, client disclosure and pairing review, session administration, erasure and disputed retirement procedures remain open. |
| W13, HOST-08, P-05, J-01, J-03, T-06, PRIV-01, PRIV-03 | Partial. `services/publication/src/contract.ts` and `contract.test.ts` check canonical fields and bytes. `services/relay/src/index.ts` controls single-use permits. `services/publication/src/index.ts` handles editions, expiry, withdrawal, reports and moderation on a separate origin. | Public output is JSON. HTML and share image delivery are outside this service. Timed erasure under load, operator duty coverage, provider restore suppression and legal review remain open. |
| W13, HOST-09 | Partial. The Worker restricts badge publication to the owner, checks observation time and increasing sequence, rejects unchanged counts and enforces a minimum hour and daily cap. | Verified sync and separate consent are client responsibilities. Real proxy caching and README behavior are unverified. |
| CLM-01, CL04 to CL06, CL18 to CL22 | Hold the affected claims. | Recheck [release evidence](../genesis/claims.md) on the exact integrated build. |

## Reproduce the findings

Follow the [local service commands](../../services/README.md). The clean source checkout used the locked offline Cargo cache, one Rust build job and prepopulated package-local dependencies through symlinks. Build checks ran first with the base Cargo lock, then with the SHA-2 0.11 consolidation in the build review. No package lock for a Worker, authority pin or production binding changed. No provider permission is needed for the synthetic checks.

Four new native controls failed on the base. An owner could retire the wrong generation. Recovery accepted an enrolled slot. An append accepted a null stage-only field. The operator issued recovery credentials for an unknown state format. All four now pass. The parser enforces fields during its first typed decode and no longer constructs a second JSON tree. Read at the current head skips the log lookup.

Additional tests rejected a parser shortcut. The base loopback server returned 200 for a positional mailbox array and a positional frame ending in null. Initial single-pass decoding also inadvertently accepted a positional command header. Serde permits arrays for derived structs. The v1 adapter now explicitly requests maps, including for nested frames and devices. Test `only_named_fields_define_wire_records` caught all three record types before that fix. The Worker harness sends a valid transition with positional frames and roster entries separately. Both must return 400 without applying the transition.

Original staging bundles returned 403 before sign-in on capacity, 400 for a valid 16 KiB message, 200 for mailbox reads after removal and 200 for a web poll without the app Origin. A direct Effect 4.2.1 check also showed that an empty Struct accepted extra keys, strings and arrays. The empty command now uses a record with no permitted values. The hosted mailbox checks the current generation, recipient and peer proof. A spent invitation cannot admit a removed member again in a later generation. The rolling login counter survives cancellation and sign-out.

The old retirement path checked inventory before proving device authority and left a race with already consumed permits. The directory now authenticates the owner before requesting the inventory check. When no live pages exist the publisher serializes a 60-second hold with that check. This outlasts both the 15-second internal authorization and the 30-second permit. A failed retirement may temporarily deny new writes. A fresh withdrawal remains available. Membership or policy changes invalidate unconsumed permits.

A scheduled cleanup exposed another failure. Direct object calls returned 200, while the scheduled Worker left its response unread and failed to finish a 12-second isolated run. `scheduledSweep` in `services/boundary.ts` now reads the bounded typed response and propagates failure through a fixed error. Both scheduled entry points run under a 20-second watchdog. The local harness checks immediate public expiry, row deletion and suspension on overdue deletion. It ages an incomplete first stage and checks that cleanup preserves a live reservation, drains the expired stage and denies a late activation. Changing synthetic timestamps in SQLite tests the decisions only. Provider wakeup timing remains unmeasured.

Native verification includes two quota tests, nine transaction tests and a loopback probe. The package checks cover type generation, type analysis, lint, staging builds, dry runs and ten tests across the three packages. Existing negative controls in `services/verify.py` deliberately trigger a restricted import and a discarded Effect. The shared boundary suite additionally checks body size, malformed input and interrupted acquisition. The joined test checks one winner for the last reservation, exact replay, 16 KiB mailbox payloads, wrong recipients and device proofs, membership removal, stale permit denial, session revocation, policy changes, public receipts and withdrawal. These controls run within a synthetic deployment only.

The initial build verifier accepted arbitrary destinations with a staging suffix and examined only settings already tagged as secret. It could overlook a configured plaintext client secret or a missing scheduled trigger. The new `validate_bindings` compares exact names, entry points, secret placeholders, public and management origins, closed defaults and schedule. In-memory changes to the three generated configurations produced 26 denials. Reproduce by changing each service target and export separately, replacing each secret by a text setting, changing each text setting to open, changing the database target, changing the scheduled triggers and adding an undeclared secret. Also verify that importing and calling `audit` under optimized Python fails before checking a package. These controls require no provider access.

## Trace a request through Effect

- TS-01, TS-02 and TS-03. A device poll enters `services/accounts/src/index.ts`, dispatches to Directory and runs `signIn` in `services/accounts/src/auth.ts`. The shared `Platform` Context service supplies time, randomness and fetch via a request Layer. The provider test substitutes a fixture Layer. The Worker supplies typed bindings directly. The build verifier checks generated types and secret placeholders. The live values receive route-specific checks, including HTTPS and origin checks, without a full startup configuration test. Keep this last item open.
- TS-04 and TS-05. The scoped reader bounds input before JSON decoding. Closed commands enforce excess-field errors. Public provider replies tolerate unrelated metadata and select the numeric account. `Reject` maps to fixed response codes. Synchronous SQL callbacks throw to trigger rollback. Unexpected failures and interruptions have unknown outcomes.
- TS-06 and TS-07. Identification registers disposal before processing the provider response. A mismatched identity still attempts revocation. Acquisition and release are bounded, the outer runner receives the abort signal, and discovery visits at most eight links two at a time. The scheduled runner awaits the same scoped program and rejects failed cleanup. Calls to the internal ACL and retirement bindings are now part of the operation deadline. No new detached work runs in a Worker.
- TS-08, TS-09 and TS-10. Package-local locks and public subpaths keep one Effect family per bundle. `Logger.layer([])`, disabled observability and disabled logpush limit application emissions. Generated cf files, Wasm and binding glue remain build outputs. No new diagnostics exception was needed. Tests include an actual workerd binding, aborting a stalled stream and two forced compiler or lint failures per package. Local checks cannot attest to provider log capture.
- SE-02, SE-06, SE-07 and RS-04. Rust 1.100.1 builds the same policy with and without the native server feature. The updates use existing Serde, Tokio and SQLite interfaces. No new runtime or package is required. QA-01, QA-03, QA-04 and RS-05 still require the integrated dependency and build evidence.

## Measure the Linux relay

Use `python3 services/self-host/probe.py "$binary" --sample` on Linux. The probe opens a fresh server and synthetic database for each trial. It activates, stages, publishes and appends once. It then alternates 20 receipt and 20 read requests using new loopback TCP connections. Each response must succeed and reads must return the exact payload. Measurements use Python monotonic time, process thread schedstat totals, /proc status and the live database plus sidecars. Numbers exclude TLS proxy and network costs.

Debian 13 x86_64, Linux 6.18.64, Rust 1.100.1 debug with debug symbols disabled, four shared CPU equivalents, concurrent builds and about 8 GiB free disk. Power mode was unavailable. Order was base, candidate, candidate, base, base, candidate, candidate, base. The base ran the original executable and the candidate included connection reuse and wire validation. These trials precede the later change to publication quota accounting and the shared SHA-2 dependency. All 320 warm calls passed.

| Observation | Base | Candidate |
| --- | ---: | ---: |
| Median and nearest-rank p95 per request, ms | 51.15 / 165.90 | 21.19 / 105.95 |
| Server CPU per 40 calls, ms in trial order | 423.52, 379.51, 344.03, 580.30 | 155.36, 111.14, 271.22, 354.81 |
| High-water RSS range, KiB | 5,668 to 5,944 | 5,660 to 5,692 |
| Live database plus sidecars, bytes | 12,288 | 238,752 |
| CPU in the next second, µs | 164, 1557, 181, 5614 | 0, 0, 0, 0 |

Each successful operation must write its quota record. Reusing one SQLite connection and its prepared statements avoids a new open and last-close checkpoint for each request. At most eight requests wait or run. A retained WAL costs live disk until checkpoint. Sustained contention, the small payload and the short idle window preclude product claims.

A separate check of the final strict decoder and shared SHA-2 build completed 40 warm requests at 52.30 / 121.43 ms median / p95, 261.13 ms CPU, 5,836 KiB peak RSS, 238,752 live bytes and zero scheduled CPU in the next second. This was an unpaired run under a different build load. It supports the CPU observation. Wall time does not establish a reliable latency improvement.

The native 32 MiB test staged 512 equal frames, published, read 64 normal pages and recovered the descriptor plus 510 archive parts in 64 recovery pages. SQLite held 1,025 rows with 33,634,913 value bytes. Two debug observations took 3.62 and 8.43 seconds. With SHA-2 0.11 under concurrent builds the next took 28.44 seconds and the final strict decoder took 18.60 seconds. The archive bytes are synthetic. The test checks page framing, identifiers, content and filtering, including exclusion of the manifest. It does not decrypt the archive.

## Measure the local Workers

Run the account and pairing command with `--measure`. This measurement used the local W8 account-v3 preview executable. The initial account-v2 path also passed separately. This joins Rust login, encrypted activation, recovery, TLS comparison and cancellation before group admission to a JS-driven service suite. The latter uses fixed v1 relay packets, checks status and compares the full read payload. Time includes the binding call and response body. Row and byte counts are a separate inspection of the relay records table. They exclude other objects, indexes, SQLite overhead and provider meters.

| Operation | Request / reply bytes | Stored rows / value bytes | Round trip µs |
| --- | ---: | ---: | ---: |
| Activate | 178 / 163 | 1 / 600 | 242,887 |
| Stage | 641 / 163 | 7 / 1601 | 674,004 |
| Publish | 188 / 229 | 7 / 1074 | 511,996 |
| Append | 360 / 240 | 10 / 1335 | 224,917 |
| Receipt | 284 / 240 | 10 / 1335 | 496,456 |
| Read | 146 / 242 | 10 / 1336 | 261,789 |
| Append after eviction | 360 / 240 | 10 / 1337 | 364,542 |
| Read after retry | 146 / 242 | 10 / 1337 | 152,997 |

The run took 105.138 s and used 26.984 CPU seconds across the child processes, including Node, workerd and the local Rust driver. Peak summed RSS sampled at roughly 100 ms intervals was 178,596 KiB. This counts shared mappings more than once and may miss short peaks. Loading local bundles through obtaining Worker stubs took 16,559 ms. Startup and per-operation timings are single observations under concurrent builds on the same four CPU equivalents. They include harness and scheduling costs. Actual Worker CPU per operation remains unknown. A separate native publication driver passed policy, consent, lost acknowledgement, status, update, withdrawal, badge and account removal against the same three bundles.

## Check build and capacity evidence

The pinned tools and package locks furnished Node 24.22.3, Effect 4.2.1, TypeScript 7.0.2, Effect diagnostics 0.78.0 and cf 1.1.0. The Rust library was also built for wasm32-unknown-unknown with wasm-bindgen 0.2.130. Sizes count the shipped JavaScript and Wasm modules, individually compressed at gzip level 9 with fixed mtime. The comparison uses the existing staging artifacts from the verified base and new local builds. Development bytes are apparent directory sizes of the three separate cached installations including local caches. They contain duplicate toolchains.

| Package | Base raw / gzip bytes | Candidate raw / gzip bytes | Local node_modules bytes |
| --- | ---: | ---: | ---: |
| Accounts | 419,859 / 101,454 | 433,383 / 104,202 | 831,518,557 |
| Relay JS | 404,814 / 98,783 | 416,830 / 101,184 | 831,409,521 |
| Relay Wasm | 382,654 / 117,296 | 387,469 / 117,636 | Included above |
| Publication | 399,890 / 97,735 | 411,648 / 100,056 | 831,459,510 |

All three local bundles fit the 1 MiB gzip Worker ceiling. The cf dry run reported 215.32 KiB for the compressed relay upload. Each separate development directory fits 1 GiB. Together they occupy about 2.49 GB. These observations do not isolate the framework's contribution. The shared Effect boundary avoids allocating a maximum-size array and then a second copy for every single-chunk request. Fragmented inputs are still bounded with exact declared-length checks. The interrupted reader test observes one cancellation and a released lock.

The monthly HOST-03 arithmetic remains USD 5.00 / 85.12 / 3,356.20 for 20 / 10,000 / 250,000 workspaces. At the model ceiling the daily envelopes leave 49,000 Worker requests, 20,000 Object calls, 920,000 rows read, 20,000 writes and 12,590.4 GB-s. Storage at 20 would be 4.3411 GB, above the 4.25 GB hold. A local 19-slot simulation still needs verification against actual meters and failed requests. The mailbox now checks live ACLs on each exchange. Directory, publisher, retries, index maintenance and cleanup all require repricing before any admission.

## Upgrade or recover

No change to the v1 binary layout, device secrets or SQLite self-host schema. The account database adds invitation generation and one-hour login accounting. The limit uses the numeric provider identifier and login time only. Expired counters are removed during the next login start or scheduled sweep. A cancellation or sign-out does not erase this control. The publisher adds a short-lived retirement hold. These tables initialize on object construction. Old invitations without a generation cannot authorize additions. Make a fresh invitation. The internal account-to-relay proof changed and the publisher accepts a private retirement check. Update all three Workers as a unit in an isolated namespace and re-run joins. Keep admission closed during any transition. Do not restore obsolete permissions or publications by rolling back code or snapshots. On uncertainty keep the namespace offline and recover from verified devices under the [operator guide](../../services/self-host/README.md).
