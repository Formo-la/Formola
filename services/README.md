# Service boundary and verification

For the separately authorized, restricted hosted trial, use the [staging procedure](STAGING.md). It covers operator setup, service checks, tester access, packaging, live acceptance and shutdown.

These are local W9, W12 and W13 systems. Read [the reference server guide](self-host/README.md), [transport contract](../contracts/hosted/README.md), [hosting decisions](../docs/genesis/hosting.md) and [replication decisions](../docs/genesis/replication.md). No registration, external credentials, live data, deployed namespace, provisioning or public traffic is required for these tests. Hosted admission and writes ship closed. Treat generated operation receipts, SQL files, login proofs, access logs, failed commands and public copy URLs as sensitive.

## Reproduce the local checks

Use the pinned root Rust toolchain, the `wasm32-unknown-unknown` target, wasm-bindgen CLI 0.2.130, Node 24.22.3 and npm with the per-package locks. After populating authorized dependency caches, these commands use no real user credentials or service accounts. Never put provider or deployment credentials in the test process. Run from the repository root.

```sh
set -eu
cargo test --locked -p formola-self-host
cargo build --locked -p formola-self-host
python3 services/self-host/probe.py target/debug/formola-self-host
services/build-policy.sh
for service in accounts relay publication
do
  (
    cd "services/$service"
    npm ci --ignore-scripts --no-fund --no-audit
    npm run types
    npm run check
    npm test
    npm run build
    npm run dry
  )
done
python3 services/verify.py
node services/relay/integration.mjs
python3 services/capacity.py
```

Adjust the binary path for a custom Cargo target directory. `build-policy.sh` resolves the actual workspace target directory via Cargo metadata. Package-local cf 1.1.0 invokes the Vite plugin. The default builds use development or closed staging. Two deployment-only staging modes select private reservations and the first internal relay binding. The dry command uses prebuilt staging output and passes `--dry-run`. The verifier checks mode, plugin, SQLite exports, exact service targets and entry points, scheduled triggers, public and management origins, telemetry controls, closed defaults, secret placeholders, generated type machinery and canaries. It emits a digest over ordered relative artifact names and SHA-256 hashes. It deliberately fails a restricted import and a discarded Effect in temporary files. Hashes identify a particular build and are not a reproducibility guarantee. No generated Worker bundles, types, private files or caches belong in source control.

The joined test loads the exact three cf bundles into a loopback Miniflare workerd instance. The harness enables local Durable Object inspection for eviction, expiry and storage observations. It ages synthetic copies, sessions, invitations and reservations inside the test databases to exercise expiry without waiting. `account-controls.mjs` checks sessions, invitations, interrupted reservations and closing with its own accounts and leaves the pilot as it found it. Do not reuse this setting against real data. In-memory bindings substitute test-only values, enable disposable admission and intercept every outbound fetch. The GitHub responses are synthetic. Real service bindings and SQLite Durable Object classes exercise authorization, signed-in discovery, ciphertext ordering and publication. Add `--measure` to the Node command for local elapsed microseconds, payload lengths and stored row totals. Add `--sample` after the Linux binary path in the Python command for a separate warm run. The [qualification notes](../docs/qualification/services.md) describe the workload and results. Synthetic transport bytes test shape and ordering only. For actual protocol cryptography, use the W8 tests separately.

For native clients against local staging, build the two trusted drivers together. The account driver compares TLS words through the hosted mailbox and aborts before admission. The publisher driver checks consent, a lost response, status, updates and withdrawal. The second command must receive a local executable path. With an older account-v2 driver omit the pairing flag and run the mailbox checks separately.

```sh
cargo build --locked -p formola-sync -p formola-publication --features formola-publication/https --example account_fixture --example hosted_fixture
node services/relay/integration.mjs --account-fixture "${CARGO_TARGET_DIR:-target}/debug/examples/account_fixture" --account-pairing
node services/relay/integration.mjs --publication-fixture
```

[`journeys.mjs`](relay/journeys.mjs) serves the same account and relay Workers on the loopback address for as long as one command runs, with 19 places and a GitHub that exists only there. The command gets `TEST_ACCOUNTS`, `TEST_RELAY` and `TEST_GITHUB`. A test approves a code by sending a made-up person to `TEST_GITHUB`. The exit code is the command's. The second line below needs the CLI, the worker and the own server from `target/debug` in `TEST_HELPER`, `TEST_SYNC_WORKER` and `TEST_SYNC_RELAY`.

```sh
node services/relay/journeys.mjs \
  cargo test --locked -p formola-sync --test worker -- --ignored hosted::
node services/relay/journeys.mjs \
  swift test --package-path apps/mac --filter AccountJourneyTests
```

## Ownership and failure behavior

- Each Worker has a separate lock and build. Account owns short-lived OAuth state, numeric identity, sessions, admission and pairing. The GitHub login and name pass through it in a single reply and are neither stored nor logged. A session is listed and revoked under the hash of its stored digest. Neither hash works as a credential. Workspace owns its encrypted log, receipts, current roster and publication permissions. Publications stores only explicit plaintext projections and management metadata. Public routes return untrusted JSON under a separate origin with no authentication actions, CSP restrictions, no indexing, no sniffing and no-store. Public rendering, HTML and raster generation belong to the separate interface work. There is no renderer with an account or relay binding.
- The Worker runtime, named service bindings, authorization, storage and lifecycle adapters are Effect TypeScript. The narrow reusable Rust protocol state machine is compiled twice, once for native SQLite and once to Wasm inside the Worker. The shared state machine avoids divergent validation, quotas, roster transitions, commit history and recovery filters between transports. This adds generated glue and a separate build target. It avoids a Rust Worker runtime. SQLite access remains synchronous and transactional on each host. The kernel accepts only three record operations and bounded prefix cleanup. No filesystem, network or database handle crosses the Wasm boundary.
- `boundary.ts` injects platform capabilities, enforces byte counts while streaming, releases readers on exit, propagates cancellation, limits request lifetime, replaces loggers and returns fixed error codes. Interruption, provider timeout, storage barrier failure and defects give unknown outcomes. Resolve the original operation before retrying. The API never forwards provider payloads, stack traces or credentials in error bodies. Errors during a DO transaction throw to roll back all mutations. Commit output waits for storage synchronization. Session and ticket hashes are computed at the trusted gateway for directory verification. The object checks current role and the digest again in the transaction. The Rust verifier uses constant-time equality and the policy adapter uses Web Crypto timingSafeEqual.
- The only test-specific Effect diagnostic downgrade is `unstableApiUsage` to suggestion in the three Vitest files. Effect 4.2.1 marks its own `it.effect` helper unstable. Recheck on every paired upgrade. All stock TypeScript diagnostics and other Effect warning/error exits remain active.
- Bindings expose only a fixed identity check, roster read/maintenance, upload permit consumption or public inventory/removal. These are internal named entry points. Never route them directly to an internet client. Access and policy changes invalidate subsequent permit checks. Work already authorized can finish concurrently. Reconcile before announcing deletion. Account closure blocks while the account owns a workspace in use or while any copies remain, and requires a recent sign-in. A blocked request changes nothing and reports every reason. A retired workspace does not block. It keeps its place, and its closed owner cannot sign in again, until the scheduled pass has drained it. The closed record also stays while an operator's block stands, for 30 days after a report and until the next UTC day after a publication. The pass asks Publications once more before it drops one. Signing in before that opens the same account. Closing deletes the account's links, so the relay refuses its devices even while another owner's roster still lists them. The scheduled directory pass treats each workspace on its own and reports a failure at the end. It verifies roster membership before detaching stale links, holds uncertain active slots, and initiates bounded draining on confirmed retirement or an expired unpublished first stage. It notes that a workspace is closing before the relay erases anything. An accepted membership cut can only roll forward.
- `reserve` replaces an interrupted reservation only for an account at its limit of two. The directory asks the relay first. It then checks activity, ticket and expiry again in the transaction that deletes one reservation and inserts the next. The 30-second margin is the one `release` uses. Relay state, a live ticket or a failed lookup keeps the reservation. The pilot ceiling is checked after the deletion, and a refusal restores it.
- Every publication read rechecks expiry. Withdrawal and takedown remove current plaintext in their write transaction. An earliest-deadline alarm and independent hourly sweep process bounded batches. An observed deletion overdue by a day blocks new posts. Moderation queues retain references and fixed reasons. Recover all publication data offline, reapply moderation and withdrawal records first and destroy uncertain rows. If continuity cannot be established, keep the namespace inaccessible. Never rely on cache expiry or restoring a previous database for rollback.

## Invitation links

The [account service](accounts/src/enroll.ts) and the [independent relay](self-host/README.md) each support `POST /v1/enroll`. It transports one sealed device request and one sealed answer per workspace. Both are opaque base64url strings of at most 12,000 characters each. The service knows the handle, ticket digest, device slots, credential digests, deadlines and membership generation. Hosted storage also associates the applicant's account and request digest. Keep the invitation secret and contents out of URLs sent to servers, logs, diagnostics and analytics.

The owner opens a link for at most seven days. Another link replaces it, including any uncollected answer. Check before replacing one. The first eligible device to apply keeps its place. Exact retries preserve the first ciphertext and original deadline. The owner inspects the sealed request and approves on the device. Only after a successful membership publication can that device deliver the sealed answer. Retrieval requires the original claimant's bearer and slot and continued roster membership. Neither the link nor this service grants access. Use explicit checks on return and after a lost response. Avoid background polling.

Hosted calls require the signed-in account session and the corresponding device bearer. The first application consumes that account's matching `/v1/request` registration. This binds consent to this workspace, generation and device. The same account can retry from a new session. Until application, ending the registering session deletes the registration. Once applied, the owner can approve even if the applicant signed out, until either deadline passes. The signed-out device cannot retrieve anything until it signs back into the same account. Account closure deletes its applications. An unrelated membership change ends pending applications. A removed device cannot collect an earlier answer. Closing or replacing the link ends delivery, and does not remove an admitted device. Use workspace removal for that. The scheduled directory sweep drops expired and retired mailboxes.

Run `node services/relay/integration.mjs` after the three local staging builds to exercise claim races, lost replies, account changes, publication and removal with synthetic isolated services.

## Recovery without a surviving device

For HOST-07 and SY-05, the hosted account route `POST /v1/recovery-info` accepts a JSON object containing only the 64-character lowercase hexadecimal `handle` and requires `X-Formola-Session`. Only a session of the original owner issued less than five minutes earlier can read the positive finalized `gen`. The response contains this one number. Authorization is checked again after the relay lookup. Each handle has 24 owner lookups per UTC day, including requests while its first upload is incomplete. The general directory limit also applies. Day counters are trimmed on expiration at login initiation or sweep and on workspace removal. The bounded allowance supports manual retries while limiting repeated directory calls. No grant or archive accompanies this response.

Self-host operators can read the same number after separately verifying the original owner. On the v1 SQLite schema use a read-only connection, bind the exact handle as parameter 1 and return the single positive integer only. No row means recovery must stop.

```sql
SELECT json_extract(CAST(value AS TEXT), '$.gen') AS generation
FROM records
WHERE handle = ?1 AND key = 'state'
  AND json_extract(CAST(value AS TEXT), '$.retired') = 0
  AND json_extract(CAST(value AS TEXT), '$.gen') > 0;
```

In both modes authenticate every `/v1/recovery` page separately and pin that generation. If a new publication wins the race, discard the incomplete archive and start again. The number is a retrieval hint. Verify the pinned owner signature, current independent floor and archive contents locally. Never claim recovery of changes beyond the verified checkpoint.

## Resource evidence and holds

`capacity.py` reproduces the dated 30-day assumptions from HOST-03. Modeled Standard totals are USD 5.00, 85.12 and 3,356.20 for 20, 10,000 and 250,000 workspaces. Daily maximum assumptions leave 49,000 Worker calls, 20,000 Object calls, 920,000 reads, 20,000 writes and 12,590.4 GB-s before free limits. The 20-slot storage allocation uses 4.3411 decimal GB and exceeds the 85% hold threshold of 4.25 GB. The admission code therefore stops at 19 in the synthetic open configuration, which reserves 4.1398 GB. General admission remains closed. Only the separately protected private trial can reserve four slots. `PILOT_SLOTS` is the operator's new-reservation ceiling. Accept only canonical decimal 0 through 19 and require `ADMISSION=open`. Invalid overrides close new admission. An absent binding preserves 19 for older installations. Pending and active spaces count together. A smaller limit leaves the existing retry receipt, initialization, discovery, recovery, sign-out and withdrawal paths intact.

`python3 services/capacity.py --funding 20 4 100 6 60` models 20 workspaces, four paying, USD 100 fixed monthly cost beyond hosting and six minutes of support for **every** workspace at USD 60 per hour. The required net USD 56.25 per paying workspace is a synthetic break-even example using the original traffic model. Supply separate fixed costs for staff and operations. Convert taxes, payment fees, refunds and discounts to net receipts separately. The calculation establishes neither pricing nor willingness to pay. Unexpected errors, indexes, repeated credential checks, traffic bursts and cleanup all consume capacity. Cost estimates and Rust quota weights require reconciliation against actual provider meters.

One local debug Linux probe during concurrent compilation produced these samples. CPU sums scheduled thread time from Linux schedstat. Wall time includes loopback and scheduling. Row and value totals are after each operation. They exclude the WAL, indexes and physical allocation. The command above produces current figures. These single observations provide no performance guarantee.

| Operation | Request / reply bytes | SQLite rows / value bytes | CPU / elapsed µs |
| --- | ---: | ---: | ---: |
| Activate | 178 / 163 | 1 / 600 | 10,503 / 129,660 |
| Stage | 641 / 163 | 7 / 1,601 | 8,396 / 104,916 |
| Publish | 188 / 229 | 7 / 1,074 | 6,255 / 100,590 |
| Append | 360 / 240 | 10 / 1,335 | 6,234 / 99,889 |
| Receipt | 284 / 240 | 10 / 1,335 | 3,632 / 74,271 |
| Read | 146 / 242 | 10 / 1,336 | 9,527 / 109,059 |
| Stale | 360 / 26 | 10 / 1,336 | 10,264 / 145,348 |
| Changed | 359 / 26 | 10 / 1,336 | 4,289 / 28,316 |
| Bad digest | 360 / 25 | 10 / 1,336 | 2,997 / 18,846 |
| Extra field | 380 / 25 | 10 / 1,336 | 1,877 / 18,677 |

Keep production disabled pending independent crypto and vault review, authenticated client and browser enrollment, real provider consent and registration, HTTPS deployment authority, TLS and origin review, ingress rate limits, metered CPU and row accounting, provider eviction and saturation exercises, 512-frame cryptographic recovery through both adapters, operational rollback, incident alerting, scheduled erasure under failure, abuse contact and duty coverage, retention review and a legally approved procedure for lost owner credentials and disputes. Local simulations cannot establish billing, regional retention, remote recovery or public takedown deadlines. The [client journal](../integrations/publication/README.md) and [offline image probe](../apps/web/test/raster.mjs) use synthetic inputs. Connect the approved UI consent flow, verify delegated provenance and evaluate actual rendering on each surface before release.
