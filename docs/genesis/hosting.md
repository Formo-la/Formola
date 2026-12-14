# Run a free relay

The service would hold encrypted changes for devices that are rarely online together. An acknowledgement means the relay accepted an envelope. Only clients can verify its contents, resolve edits or confirm reconstruction. See [replication](replication.md) for the normative wire bounds and state transitions. No provider account, app, paid plan or deployment was created in this research.

## Choose the boundary

Evidence references lead to the register below. Choices apply to hosted sync only. All gates are future work. M denotes machine evidence, H a review or operational drill.

| ID and status | Requirement and reason | Acceptance |
| --- | --- | --- |
| HOST-01 B | Free to users, optional, on demand, encrypted before transfer. Retain complete local use through any service loss. | M disconnect, restart, continue editing and export. H inspect data flow and enrollment disclosures. |
| HOST-02 D | One TypeScript Effect Worker and one SQLite Durable Object per hosted workspace. Keep related checks and writes together. | M concurrent append, revocation, eviction, duplicate and stale checkpoint fixtures. H inspect trust boundaries and portability. |
| HOST-03 P | Limit admission, per-workspace consumption and account spend before expanding access. Cap damage without a paid tier. | M quota edges, hot workspace, cleanup and resume. H reconcile meter breakdown to the next capacity envelope. |
| HOST-04 B | Use cf for provider workflows and [TS-01](../../governance/snapshot/chapters/typescript.md) for every first-party TypeScript package. Keep privileged work separate from builds. | M pinned help, type check, project dry run and artifact verification. H review bindings, credentials and release authorization. |
| HOST-05 D | Keep operational visibility at aggregate level. Prevent activity data becoming a second issue store. | M inspect emitted fields and deployed configuration with synthetic data. H check actual provider retention and operator access. |
| HOST-06 D | Use additive storage migrations and recover from trusted clients. A provider rollback can restore obsolete access. | M rehearse mixed versions, lost responses and export into a fresh endpoint. H review withdrawal and recovery drills. |

| Candidate | Evidence and consequence | Recommendation |
| --- | --- | --- |
| Worker with SQLite Durable Objects | H3, H4. Atomic changes within one workspace, no cross-object transaction needed. Hot workspaces serialize. Proprietary binding, runtime and billing terms. Keep object adapters behind a versioned HTTPS contract. | Adopt for a bounded pilot. |
| Same service with a Rust Worker | H5. Rust compiles to Wasm with JS glue. The native process, IPC and local SQLite file assumptions would still need replacement. An opaque relay has little domain computation to share. A second compile target and binding layer buy little here. | Reject for this boundary. Revisit only for a measured CPU bottleneck. |
| Persistent socket or separate blob store | H6. Hibernation can reduce socket charges, but adds connection state. Chunked checkpoints fit the same object. A second store would require cross-store publication, orphan cleanup and billing. | Defer both until latency or payload evidence warrants either. |
| cf with Vite plugin v2 | H1, H2, HX1. Typed bindings and explicit Build Output, meaningful developer-tool cost. Keep out of client packages. | Adopt upstream tools. Report binding or generation bugs upstream before patching. |

## Handle one exchange

1. An enrolled client sends a bounded HTTPS request to a fixed versioned route. Keep opaque identifiers out of URLs. Disable caching and body logging. Allow only intended web origins, never treating origin checks as authorization. Check method, framing, lengths and header shape before buffering. Count streamed bytes even without Content-Length. Reject compressed request bodies in v1. Allow for browser preflights in traffic tests.
2. The Worker uses a request-scoped Effect environment, injected namespace and one stub call via `getByName` using the canonical opaque workspace handle. Only this boundary and the object handler run effects. Await cleanup and avoid shared fibers, pending timers and cross-request promises. Use narrow signal-aware adapters. An interrupted caller can still have committed. Resolve by receipt. Keep domain content and decryption keys out of this path.
3. Inside the object, hash the per-device random bearer credential using Web Crypto SHA-256 before opening a transaction. Compare fixed-size digests with `timingSafeEqual`. Recheck the current ACL, permission, generation, limits, receipts and head inside one `ctx.storage.transactionSync` callback. Reject unauthenticated requests without initializing persistent tables. Never write on arbitrary object lookup. Use bound SQL, consume cursors synchronously, roll back all partial writes by throwing within the adapter and map to typed failures outside. No Promise or Effect runtime inside the callback. Return a receipt only after the write has cleared the storage durability barrier (`await ctx.storage.sync()` and normal output gates). A failed wait means outcome unknown.
4. Store a metadata row for head, generation, ACL version and byte/row counters, a bounded device table, ordered ciphertext rows keyed by sequence with unique frame receipts, checkpoint chunks keyed by generation and part, and the bounded Commit ring. Receipt comparisons cover exact content. Reads select one generation and bounded cursor range. A stale generation forces renegotiation. The object orders bytes. It never interprets issue revisions.
5. Follow SY-03 through SY-06. The owner pause before acceptance is bounded. Owner Commit acceptance and ACL change share a transaction. Newly added devices cannot read until publication. Reserve transition space even at the tail limit. If the owner stops after acceptance, other remote writes wait for the owner to resume. Stage after acceptance. Atomically publish the validated chunk manifest and opaque Welcome together only after the cut. Validate lengths, numbering and transport digests here. Clients verify the authenticated contents. An expired stage cannot restore removed access. Resume from the committed transition. Retire at most 128 obsolete records per cleanup transaction on subsequent calls. Complete cleanup before permitting another stage. A full tail alone needs at least 128 such transactions at one row per frame. Model that burst separately from average traffic. Expired data becomes inaccessible at expiry but may occupy storage until cleanup. Never buffer a full checkpoint.

## Admit a workspace

HOST-03 and HOST-06 apply to the limited pilot. One operator serializes allocations in a protected local capacity register. Keep only an opaque slot, its current handle, creation deadline, state and the day its budget can be reused. Retain this while pending, active or draining. No separate online directory is required.

The operator draws a fresh independent 256-bit handle with an OS secure random generator for every new allocation. Never take a handle from the applicant or derive it from a local workspace ID. Record the pending slot before attempting creation. A privileged reserve action binds the handle to the initial owner credential digest received through an authenticated channel. Reject overwrite. Give this action a fixed five-minute acceptance window, checked inside the object immediately before writing. An exact repeat within that window can only resolve the same binding. Never extend the window on retry. A lost result requires a privileged status read against the same slot before proceeding. If unresolved, hold the slot and block replacement. If absent after expiry, abandon it and use a new random handle for any later allocation.

The matching owner activates the reservation once. A retry checks the original activation receipt while the binding exists. Device calls can wake an object but cannot allocate a slot or re-create missing state. Separate creation authority from device credentials. Do not persist the device token or personal contact details in the relay.

The provider can still see request credentials at TLS termination, timing, source IP, object associations, roles, counts and sizes. Relay trust never grants decryption authority. A compromised service can disrupt availability. User-facing membership proofs remain independent of its ACL.

## Bound daily consumption

HOST-03 pilot parameters apply alongside SY-03. A burst cap of 60 calls per device and 240 per workspace per minute alone allows one device 86,400 counter writes a day. Apply the following nontransferable budgets per workspace per UTC day as well. Reset on the next admitted call after 00:00 UTC. Reserve an extra 12 calls per minute exclusively for the control row below.

| Admitted work | Calls | Estimated rows read | Estimated rows written |
| --- | ---: | ---: | ---: |
| Ordinary sync and incremental cleanup | 1,350 | 100,000 | 1,500 |
| Owner checkpoint staging and verification | 500 | 40,000 | 2,000 |
| Reserved owner and operator control, including transition, publish and retirement | 150 | 10,000 | 500 |
| Total | 2,000 | 150,000 | 4,000 |

Keep minute and daily tallies together in one bounded, unindexed row. Within the operation transaction check the applicable pool before work and debit one call and conservative row estimates, including this counter write. Derive upper estimates per operation from the locked schema, query plans, page length, index changes and deletes. Validate against actual cursor row counts, including rarely used paths. Admit only if every dimension fits. Split cleanup batches to fit. Debit accepted retries too. Refuse exhausted requests without further counter writes. Return the next eligible time and preserve client work. Never advance a protocol cursor on refusal.

Before an owner pause, price the entire intended transition and packed checkpoint against remaining protected pools, including a retry margin. If it cannot fit, defer the cut before Commit acceptance. Prove the maximum SY-03 checkpoint fits a fresh allowance with measured query counts before enabling the pilot. A post-acceptance interruption follows SY-05 even if staging has to restart after a daily reset. Keep at least 10 control calls, 500 reads and 100 writes within the control pool exclusively for closing access and confirming retirement. Use the ordinary pool for bulk deletion after access closes. Test shared load, day rollover, eviction, lost replies, maximum stages and retirement under exhausted ordinary quotas.

The operator counts each reserved, active or draining slot against both storage and daily budgets. Abandoning a failed reservation cannot release its daily budget until UTC rollover. At 20 slots the envelope is 40,000 admitted calls to each service, 3 million estimated reads and 80,000 estimated writes daily. Admit only if projected totals including other account usage, duration, storage and traffic outside the workspace counters fit each Free limit with headroom. Use a dedicated account for the pilot. Freeze admission on stale inventory, missing provider usage data or unexplained excess. At 85% of any observed daily provider meter use the reviewed Worker configuration switch to suspend ordinary exchanges pending review or reset and prioritize control requests where possible.

Rate-limit failed attempts before persistent work. Volatile counters are advisory. Rejections, authentication reads, rolled-back work, browser preflights, delayed accounting and unexpected write amplification can consume shared capacity outside the envelope. Even the protected allowance can fail when the provider blocks an account. Never report revocation or retirement until verified. Hold public self-service admission until trials establish effective abuse controls.

The relay exposes only enrollment, access management, append, catch-up, transition, checkpoint and removal operations. Implement search and external content workflows on trusted endpoints. Replacing the provider means satisfying the same per-workspace compare-and-swap, durability and pagination fixtures. Keep no provider identifier in the portable export.

| Condition | Host response to specify | Client duty |
| --- | --- | --- |
| Authorization missing or revoked | Deny access without revealing whether an unknown handle exists. | Stop automatic sends. Preserve local changes and offer trusted re-enrollment. |
| Retained exact duplicate from a currently authorized writer | Return the original receipt before treating an old head as a conflict. Reject identifier reuse with different bytes. | Reconcile the same attempt. Never regenerate its payload for retry. |
| Head changed or cursor expired | Identify the current generation and required catch-up for an authorized peer. | Verify missing commits and checkpoint before rebasing any pending work. |
| Tail full or transition pending | Report the required owner action. Keep reserved transition space. | Continue locally. Surface blocked synchronization without an automatic retry loop. |
| Interrupted response or missing storage confirmation | Do not infer failure or success from silence. | Inspect the receipt, then follow SY-04 including the compacted-history case. |

## Operate within limits

H3 through H7 are the provider basis on 2026-12-13. Workers Free allows 10 ms CPU per HTTP request. Paid defaults to 30 s with a 5 minute maximum. A Durable Object has a separate default 30 s CPU limit per request. A 128 MB isolate can be shared. Each invocation has at most six simultaneous outgoing connections. Worker startup is limited to one second and uncompressed size to 64 MiB. Pilot policy for Paid is to test a 100 ms CPU ceiling and raise only with measured justification. Measure both cold startup and warm exchanges. Keep one request active per client per workspace.

SQLite objects allow 10 GB each subject to the account limit, rows up to 8 MB and 100 parameters per query. Use several prepared statements inside one transaction if needed. SY-03's 512 KiB pages fit well below these size limits. Per-object consistency does not extend across workspaces. Requests can interleave at asynchronous boundaries. Use persistent state after any restart. No periodic server polling, continuously running background task or open socket is necessary. Idle objects eligible to hibernate incur no duration charge. Awaiting unnecessary work can prevent hibernation.

Use built-in aggregate metrics for Worker traffic, CPU and errors, namespace storage, invocation counts, duration and isolate memory. Watch charge and error trends after changes. Inspect SQL row counts in instrumented synthetic trials. Disable invocation logs, issue capture, traces, log export and application event collection at the relay. Keep no independent per-request history. Do not use operator tools to browse individual activity. Provider metrics may allow object-level filtering and Worker metrics can be queried up to three months back. SQL point-in-time recovery covers a 30-day window. Neither fact establishes a provider purge deadline. Verify current terms, retention and region before opening enrollment.

On owner-requested removal, persist the closing state, deny device access immediately and mark the operator slot draining. Wait out the original reservation window. Complete bounded cleanup over subsequent privileged calls, potentially across days. Use the object's atomic `deleteAll()` only for the bounded remainder. Verify absence through the privileged channel. A lost response requires another status check. Device denial alone cannot prove deletion. Release the slot only after confirmation and UTC budget rollover. Remove the slot record then. Explain possible provider retention and surviving local copies.

Deletion removes receipts and any handle history in that object. Do not promise permanent uniqueness. The chance of a random collision across n independent allocations is at most `n(n-1) / 2^257`. Reject occupied handles and bind any future enrollment to fresh credentials and group identity. Test delayed reserve and activation messages after deletion. Retain active encrypted data until replacement, owner deletion or disclosed shutdown, including dormant workspaces. Budget for them.

## Model the bill

USD estimates for one otherwise unused account and a 30-day month. Infrastructure only. Users pay zero. Support, tax, DNS, separate environments and any extra telemetry are outside this estimate. No separate Workers bandwidth charge in H6. The published SQLite pricing partial still links to an old billing-start notice. Budget all published rates and check the actual invoice before expansion.

| Meter | Free ceiling per day unless marked | Paid included monthly | Overage per million units unless marked |
| --- | ---: | ---: | ---: |
| Worker calls | 100,000 | 10 million | $0.30 |
| Worker CPU ms | 10 ms per invocation | 30 million | $0.02 |
| Object calls | 100,000 | 1 million | $0.15 |
| Object GB-s | 13,000 | 400,000 | $12.50 |
| SQLite rows read | 5 million | 25 billion | $0.001 |
| SQLite rows written | 100,000 | 50 million | $1 |
| SQLite storage | 5 GB total | 5 GB-month | $0.20 per GB-month |

Model assumptions per active user are one distinct workspace and two devices. Each device reconnects four times a day for one pull per encounter. Four of the eight encounters include an append. That yields 240 pulls and 120 appends per month. Assume one preventive 2 MiB checkpoint per month uploaded and downloaded once in four packed pages each, plus 32 calls for control, retry and maintenance. Budget 400 Worker and 400 object calls. Assume one object call even for overhead in this estimate. Browser preflights, rejected traffic and extra pages can change the ratio.

Each append carries four 2 KiB frames, each edit reaches one other device. Bidirectional traffic per workspace totals `(2 * 120 * 4 * 2 + 4096 + 400) KiB`, allowing 1 KiB exchange overhead per call. Assume 6 decimal MB billed on average including checkpoint, history, slack, indices, staging and metadata. Model 5 ms Worker CPU, 40 ms active object wall time and 8 rows read per call. Allocate 24 written rows per append including eventual cleanup and index changes, 400 counter writes and 320 other writes per month for 3,600 writes. These are workload assumptions, never measurements. One counter write already covers both quota windows. Daily admission reserves pessimistic capacity. The monthly estimate prices expected consumption, excluding exceptional teardown bursts.

Start with $5 for Paid. For each meter subtract included usage and floor excess at zero. Multiply excess in millions by the quoted rate, rounding billable object units up to whole billing increments per H6. Use decimal GB-month for storage. Object duration uses `calls * 0.040 * 0.128` with no overlap assumed. Avoid counting the subscription twice.

| Case | Users / devices | Calls per service | CPU ms / GB-s | Read / written rows | Stored GB / transferred GB | Paid estimate |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Small | 200 / 400 | 80,000 | 400,000 / 409.6 | 640,000 / 720,000 | 1.2 / 1.31 | $5.00 |
| Medium | 10,000 / 20,000 | 4 million | 20 million / 20,480 | 32 million / 36 million | 60 / 65.70 | $16.45 |
| Growth | 250,000 / 500,000 | 100 million | 500 million / 512,000 | 800 million / 900 million | 1,500 / 1,642.50 | $1,217.75 |

Growth arithmetic is $5 base, $27 requests, $9.40 CPU, $14.85 object calls, $12.50 duration, $0 reads, $850 writes and $299 storage. Doubling written rows adds $900. Every additional 10,000 dormant workspaces at 6 MB add 60 GB and roughly $12 monthly above the inclusion. A cold device pulling 32 MiB uses at least 64 pages. A busy shared workspace has more fanout than this personal-use scenario.

Small scenario averages could fit Free at $0 with 24,000 daily writes, subject to every limit including peak CPU. Even 200 full 32 MiB checkpoints exceed its 5 GB storage. Never promise that capacity on Free. Before admitting a slot, reserve for peak active and staged data, retired rows, Commit ring, index overhead and headroom. Start by testing a 192 MiB per-slot allowance and limiting Free to 20 slots, under 4.03 GB reserved. Verify actual billed bytes after churn and garbage collection. Reserving that amount for 250,000 slots would exceed 50 TB. Use growth figures for stress planning only.

Require funding and authorization before moving to Paid. Use separate account-wide Worker and object spend policies, notification before the limit and staged admission closure as the storage reserve fills. Reconcile weekly and after each release. Neither policy caps storage charges or the subscription. Enforcement lags and in-flight work can continue. A policy can block reads as well as writes. Provide a visible pending state, honor backoff, preserve local changes and retry by receipt after recovery. Free daily limits reset at 00:00 UTC. Do not assume that reset fixes storage exhaustion.

For shutdown, stop new reservations, announce a final synchronization window and deadline, support local export and move to a compatible endpoint through new credentials and a verified fresh enrollment. Cut over once, never dual-write independently. Without advance notice only already downloaded state and independent backups can be promised. For provider recovery isolate restored data first. An old ACL, head or epoch must never be put back into service automatically.

## Build through cf

Future workflow, conditional on the hosted work package. Use project-local `cf@1.1.0` from a locked tool graph, Node 24.22.3 for tooling and Vite 8.4.2 with `@cloudflare/vite-plugin@2.0.3`. Pin Effect and TypeScript per the [language chapter](../../governance/snapshot/chapters/typescript.md). These versions have compatible declared Node and plugin peer ranges. A full relay build, runtime execution and deployment compatibility remain unverified. Stage upgrades together. Recheck flags, generated types and the newest supported plugin before adoption.

1. In the relay package, use the Cloudflare Vite plugin through `cloudflare()`. Declare the complete configuration per mode in `cloudflare.config.ts` via `defineConfig` from `cf/config`. Reject accidental missing modes. Keep configuration declarative. No remote bindings in development. Require distinct worker names, namespaces, test credentials and explicit account selection for each remote environment.
2. Set `worker.name`, `entrypoint` with the `cf-worker` import attribute, and `compatibilityDate` initially `2026-12-08`, matching the inspected plugin's bundled runtime baseline. Review flag changes and retest on date bumps. Declare the exported class in `worker.exports` with `exports.durableObject({ storage: "sqlite" })`. Reference that same worker name and class through `worker.env` and `bindings.durableObject({ worker: workerName, exportName: "Workspace" })`. The class must exist in the entry module too. Keep a stable namespace. Class lifecycle is declarative, separate from SQL schema migrations.
3. Set `worker.observability.enabled` and `worker.logpush` false. Specify `worker.limits.cpuMs` for the paid trial. Use `bindings.secret()` for operator-only service secrets. Never put actual values in code, command arguments, client builds or fixtures. Inject `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` from a protected store into the reviewed cf deployment process alone. Keep them separate from runtime secrets. Keep deploy credentials unavailable to fork jobs. Use a separate restricted billing identity. Interactive operators use `cf auth login` when authorized. Set `CF_SEND_TELEMETRY=false` in tooling.

Run future checks from the configured package with the pinned local binaries on PATH. Keep local serving in its own session with synthetic data.

```sh
cf dev --mode development --host 127.0.0.1
```

Run these separately on the reviewed staging configuration. Type checking is explicit because the delegated build can bypass package scripts.

```sh
cf workers types --mode staging
tsc --noEmit
cf build --mode staging
cf deploy --prebuilt --mode staging --dry-run
```

Inspect generated `.cloudflare/types`, `.cloudflare/output/v1`, selected mode, worker, bindings, bundle contents, compatibility date and recorded artifact hash. Only a later authorized release job with the verified build may run `cf deploy --prebuilt --mode staging --no-provision --durable-objects-code-update-mode immediate`. The provisioning flag protects against implicit provisioning of missing binding resources. It does not prevent class lifecycle effects. Review those separately before initial rollout. Never suppress a conflict with force. Immediate updates can reset active objects. Rehearse that interruption and safe receipt lookup. Repeat the gates on an independently built production mode before any production authorization.

Use a schema marker, bounded idempotent upgrades per object, readers compatible across adjacent releases and a separate retirement step once rollback is unnecessary. Recover code by redeploying the last compatible reviewed Build Output through cf. Never assume code rollback reverses data migrations. Point-in-time recovery requires an authorized remote exercise. Local simulation lacks the provider log. The CLI's SQLite export is sensitive and cannot substitute for an endpoint-independent client export.

For agents, search generic phrases via `cf cli search "Manage Durable Objects"`. Inspect generated operations via `cf schema billing spend-policies create`, hand-written workflows via `cf deploy --help`. Keep stderr separate from stdout and inspect exit status. Review account, body and spend effects before any authorized mutation. List active policies with `cf billing spend-policies list` only when authorized. H7 documents separate products `workers` and `durable_objects` and actions `notification` and `usage_block`.

No missing cf command was identified for this planned path. A dry run cannot confirm remote namespace creation, limits, billing activation, policy rights or data recovery. If the pinned CLI lacks a required operation, record the exact help output and version, verify the documented API with upstream, and hold that operation for a tested cf update. Do not substitute a Wrangler command.

## Evidence register

Accessed 2026-12-13. P records describe published artifacts and documentation. Live service behavior remains unverified. The developer site returned a network denial. Its official production documentation sources below resolved at commit `fdfea8bce2d2279c4429b97e8927fe03c7201000`, including the rendered-page partials. Source inspection used `git ls-remote`, `curl`, archive extraction, `rg` and comparison of the cf tarball's SHA-512 with npm integrity. Upstream test files were inspected. Execution was limited to HX1 and arithmetic checks.

- H1 P. [cf registry](https://registry.npmjs.org/cf), [package](https://registry.npmjs.org/cf/-/cf-1.1.0.tgz), [release source](https://codeload.github.com/cloudflare/cf/tar.gz/refs/tags/cf%401.1.0), [main snapshot](https://codeload.github.com/cloudflare/cf/tar.gz/refs/heads/main). The latest npm tag was 1.1.0, published 2026-12-10. The release archive identified commit `fc9d819f5bc4abb1f086e50eb39c833dbf7d45b3`. Main was `c0091b08835cacab54b709f5782b98cca9f6840a`. Inspected AGENTS, LICENSE-MIT, package metadata, changelog, `packages/cli/src/commands` dev, build, deploy, workers/types and generated billing, plus `__tests__/commands/deploy/durable-objects-code-update.test.ts`. The latter mocks upload and deployment. CLI delegates project builds and distinguishes code update strategies. Node ranges include ^24.22.0. Four direct runtime dependencies include Miniflare and config helpers. The unpacked CLI alone is 21,016,785 bytes. Use as tooling with its public config entry point. No dependency on CLI internals.
- H2 P. [CLI overview][overview], [agents][agents], [project commands][projects], [CI][ci], [configuration][config], [compatibility dates][dates], [plugin metadata](https://registry.npmjs.org/@cloudflare%2Fvite-plugin/latest), [plugin source](https://codeload.github.com/cloudflare/workers-sdk/tar.gz/8ec5f3dd6ed1492198b961ce5ebe51b269fecb86), [Vite metadata](https://registry.npmjs.org/vite/latest). Inspected `packages/vite-plugin-cloudflare` changelog 2.0.3, manifest, build-output plugin and durable-objects playground configuration and counter test. Plugin peers allow Vite 7 or 8, with seven direct dependencies including Miniflare 5.20261208.1. Checked `@cloudflare/config` 1.1.1 type declarations for limits and observability. Plugin preview persistence and deployment still require integration tests. For both cf (MIT or Apache-2.0) and the plugin (MIT), choose the MIT grant as published. Retain copyright and permission text in any redistributed copies. Audit locked transitives separately before distribution.
- H3 P. [Object consistency][consistency], [namespace][namespace], [SQL cursors and recovery][sql], [transaction and sync methods][transaction], [lifecycle][life]. Single-object guarantee, restart, cursor hazards, billing of indexes, 30-day recovery and no local recovery log.
- H4 P. [Worker limits][limits], [object limits][dolimits], [Web Crypto][crypto], [provider encryption][security]. Host capabilities and boundaries. Provider-managed keys do not deliver client confidentiality from the operator.
- H5 P. [Rust on Workers][rust] covers `wasm32-unknown-unknown`, generated JS and binding requirements. I. Native file-backed storage is outside this model. No Rust relay build was attempted.
- H6 P. [Workers pricing][pricing], [object pricing][dopricing], [object rate table][rates], [SQLite billing note][note], [storage FAQ][faq]. The estimates above apply the tables to assumptions. No latency or usage data was observed.
- H7 P. [Worker spending limits][spend], [object spending limits][dospend], [cf billing guide][billing], [Worker metrics][metrics], [object metrics][dometrics]. Account scope, excluded storage, lag, CLI policy versions, operational visibility and retention caveats.

### HX1. Check release behavior

The project command reference omits the new object update flags. Does the published executable actually expose them, and can a credential-free agent inspect billing requests locally? In an empty scratch directory on Linux with Node 24.22.3, the unpacked CLI alone supported discovery but project help lacked config dependencies. Installed only the developer CLI in isolation. The probe commands were repeated against the isolated install.

```sh
mkdir -p test empty
npm --prefix "$PWD/test" install --no-fund --no-audit --ignore-scripts --no-save --no-package-lock --omit=optional cf@1.1.0
run_cf_probe() {
  env -i HOME="$PWD/empty" CI=1 CF_SEND_TELEMETRY=false PATH="$PATH" node test/node_modules/cf/bin/cf "$@"
}
run_cf_probe --version
run_cf_probe cli search "Manage Durable Objects"
run_cf_probe schema billing spend-policies create
run_cf_probe billing spend-policies create --help
run_cf_probe billing spend-policies create --action usage_block --product-id durable_objects --name "Staging limit" --enabled true --threshold-cents 500 --dry-run
run_cf_probe dev --help
run_cf_probe workers types --help
run_cf_probe build --help
run_cf_probe deploy --help
```

Observed 1.1.0, object discovery, a POST preview with a placeholder account and 500 cents, and both code-update flags in deploy help. The isolated install added 32 packages and used about 60 MiB by `du -sh` with optional dependencies omitted. This is a discovery probe only. The amount in the preview is synthetic. No authentication, provider change, project build, project dry run or remote test occurred. A full development install must include required platform binaries.

[overview]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/cf/index.mdx
[agents]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/cf/agents.mdx
[projects]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/cf/projects/index.mdx
[ci]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/cf/ci.mdx
[dates]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/configuration/compatibility-dates.mdx
[consistency]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/concepts/what-are-durable-objects.mdx
[namespace]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/api/namespace.mdx
[sql]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/api/sqlite-storage-api.mdx
[life]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/concepts/durable-object-lifecycle.mdx
[limits]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/platform/limits.mdx
[dolimits]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/platform/limits.mdx
[crypto]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/runtime-apis/web-crypto.mdx
[security]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/reference/data-security.mdx
[rust]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/languages/rust/index.mdx
[pricing]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/platform/pricing.mdx
[dopricing]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/platform/pricing.mdx
[spend]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/platform/spend-management.mdx
[dospend]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/platform/spend-management.mdx
[billing]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/billing/manage/spend-management/cli.mdx
[metrics]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/observability/metrics-and-analytics.mdx
[dometrics]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/observability/metrics-and-analytics.mdx
[config]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/partials/workers/cloudflare-config.mdx
[transaction]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/partials/durable-objects/api-storage-other-methods.mdx
[rates]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/partials/durable-objects/durable-objects-pricing.mdx
[note]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/partials/durable-objects/do-sqlite-storage-no-bill-note.mdx
[faq]: https://raw.githubusercontent.com/cloudflare/cloudflare-docs/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/partials/durable-objects/do-faq-pricing.mdx
