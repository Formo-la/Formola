# Check optional device clients

Independent qualification begins at fd4e1fcf1cb9074270fff9e1212dea0a56473bf3 with [Genesis 3.0.0](../genesis/README.md) and [Bible 4.0.0](https://github.com/Formo-la/Bible/blob/2f8ce11cd1853f8b848bcc50eb3c79074b17eb61/BIBLE.md) at 2f8ce11cd1853f8b848bcc50eb3c79074b17eb61. The W10 and W13 device reviewer owns integrations, contracts/extensions, contracts/machine and this record. Inspect authorization, disclosure, repeated effects, cancellation and independent consumer outcomes. Cover MA-01 through MA-04, EXT-01 through EXT-03, OBS-01, HOST-08 and HOST-09 under SE-03, SE-04, SE-08, SE-09, PRIV-01 through PRIV-05, RS-01 through RS-05, PERF-01 to PERF-03 and QA-01, QA-02, QA-06 and QA-07. Use synthetic local fixtures, offline pinned consumers and locked builds. Keep gate M and external claims subject to independent review. The initial pin and negative checks passed via `python3 tools/check.py`.

## Read the boundaries

The trusted local process can already act as its OS account. A grant authorizes only broker operations. A peer can retain or forward disclosed fields. The broker owns the peer, grant, selection, operation limits and Stop. It calls the Rust store which maps peer identifiers to private UUIDs, checks the grant debit and writes the domain change plus receipt in one SQLite transaction. The proposal path needs a separate local decision. Ordinary local work starts none of these processes. See the [machine contract](../../contracts/machine/v1/README.md) and [Powers procedures](../../integrations/powers/CHECKS.md).

| Requirement | Status and observable evidence | Remaining limits |
| --- | --- | --- |
| F-02, MA-01, API-02, API-04, SE-08, SE-09 | Verified for local machine v1 over the supervised pipe. The independent terminal driver checks the exact request schema digest, response schema, denied field, one review, replay, stale read, stored revision and scoped receipt. | This profile has no general CLI forwarding, public HTTP or always-online mode. Trusted local v2 has separate authority. |
| MA-02, AI-01 to AI-03, PRIV-01 to PRIV-05 | Partial. Verified on the local Owner path. The [scenarios](../../integrations/powers/src/scenarios.rs) exercise one-issue selection, hidden data, debits, stale approval, broker Stop, replay, cancellation before commit, expiry and receipt reopening. | Shared, sampled and unauthenticated workspaces remain ineligible. Physical suspension, disconnected devices, controller trust decisions and OS enforcement require separate review. |
| MA-03 | Partial. The opt-in mutual TLS 1.3 adapter accepts only IPv4 loopback. The certificate trial tests pin substitution, revoked client, expired CRL, wrong DNS, listener closure and Stop. | Managed-network admission, OS key custody, revocation operations and enrolled Owner cut verification stay disabled. |
| MA-04, EXT-01, QA-07, CL27 | Partial. Independent Python and Node MCP consumers, a deliberately wrong client, real writer checks and a pinned OpenCode control. | One-shot discovery fails. The dedicated private lease can verify a fresh catalog. No inference, conversation isolation or approved OpenCode tool execution claim. |
| EXT-01, EXT-02, API-05 | Partial. Supervised local Git worktree, selection-only command, changed digest, one-shot plugin, stopped process group and separately approved suggestion. A trusted Rust host can supply a separately reviewed draft callback. | The terminal has no GitHub issuer. It discards diagnostic bytes. A detached process can persist. There is no sandbox, automatic cleanup of worktrees or guarantee of stopping externally dispatched work. Other platforms and interactive process controls remain unqualified. |
| EXT-03, CL14 to CL16 | Partial. [Device adapter](../../integrations/github/README.md) with synthetic provider responses, real store and durable ledger. Test rejected identity, stale review, lost responses, conditional transitions, bot grants and permissions. | This is a library boundary. The trusted host still owes authenticated installation and consent, event scheduling, vault and issuer integration, independent Git worktree verification and external reconciliation. Shared-workspace automation is disabled. The fixture does not prove multi-device PR event convergence or live provider behavior. |
| HOST-08, CL21 | Partial. [Publication client](../../integrations/publication/README.md) checks exact plaintext and expiry, authority, previous editions, rejected, delayed and lost replies, disable and withdrawal. Credential headers stay on the intended origin. | Synthetic verified-session inputs require an authenticated W8, W9 and W12 host. Rustls live transport stays closed. Service-side deletion, abuse handling and real provider retention need separate verification. |
| HOST-09, CL22 | Partial. Competing badge approvals, ownership, count changes, coalescing, daily cap, missing provenance and delegated facts are checked through the client state and journal. | No README edit or proxy recall. A designated device, actual hosted origin and third-party cache behavior remain unqualified. |
| OBS-01, F-06, RS-03 | Inadequately verified. Source inspection found no first-party analytics client, telemetry queue or new agent runtime. The probes use Python, shell and JavaScript. The GitHub ledger now directly uses the already locked rustix Unix process API for the effective user ID. No new third-party package or version was added. | No release network capture or mobile and Mac audit. Third-party hosts run under separate authority. |

## Diagnose OpenCode

Run [the offline probe](../../contracts/extensions/check_opencode.sh) with a verified local bridge and the pinned Linux executable. Each leg starts from an independent empty Git project and private home in Bubblewrap with all namespaces isolated, a cleared environment and no external network. Both use the identical project profile and literal arguments. One executable is a [single-tool control](../../contracts/extensions/probes/opencode.py) independent of Formola. The other is the full CLI. Only listing, startup and tool counts are recorded. The harness exits 42 if a required listing fails, even if the later shared listing succeeds.

In an initial control trial the standalone and first shared commands both returned empty. The control process first started 6.287 s after the shared command had exited. It received initialize 2 ms later and listed its tool within 383 ms of launch. A separate deliberately failing executable also returned an empty initial listing. The shared service then reported the launch failure. In the private server log shutdown started just after the empty response. An attempted third-party model-catalog lookup failed inside the isolated network.

On the final executable the independent control again returned empty from both cold commands. It started 15.895 s after the first shared listing exited and received a request for its one tool 67 ms after launch. The full CLI returned two tools on the delayed connection. Its initial and standalone commands both returned empty. The comparison returned 42. The earlier run used the small discovery example, followed by two full CLI rounds. See the `opencode` section in the raw samples for elapsed timestamps relative to each isolated profile.

The observed false empty listing precedes transport launch. The same configuration later parses and negotiates. This rules out a Formola handshake failure as the cause of those cold listings. The evidence places the race in the pinned client's startup and listing sequence under isolation. It does not identify an upstream source line, isolate the effect of offline catalog loading or establish behavior on a connected host. Retrying on a shared service cannot meet the single-session grant contract. Keep this target off. The independent MCP clients remain available.

### Retain one private instance through discovery

The new [lease probe](../../contracts/extensions/probes/opencode_private.py) uses the reviewed 2.6.3 executable and the same local MCP profile. The [one-shot command](https://github.com/anomalyco/opencode/blob/af61279cc079a90a911258eea4d20790a4ad2ac7/packages/cli/src/commands/handlers/mcp/list.ts#L9-L19) takes a single snapshot. The [HTTP handler](https://github.com/anomalyco/opencode/blob/af61279cc079a90a911258eea4d20790a4ad2ac7/packages/server/src/handlers/mcp.ts#L32-L38) reads [current entries](https://github.com/anomalyco/opencode/blob/af61279cc079a90a911258eea4d20790a4ad2ac7/packages/core/src/mcp/index.ts#L1353-L1369). [Initial reconciliation](https://github.com/anomalyco/opencode/blob/af61279cc079a90a911258eea4d20790a4ad2ac7/packages/core/src/mcp/index.ts#L1251-L1286) populates those entries and launches connections asynchronously. An early empty result can precede both configuration and transport. Increasing the bridge timeout cannot keep a terminated parent alive.

The probe follows the [standalone launcher](https://github.com/anomalyco/opencode/blob/af61279cc079a90a911258eea4d20790a4ad2ac7/packages/cli/src/services/standalone.ts#L17-L58). It retains the private child's stdin, checks authentication on loopback and polls the [public listing](https://github.com/anomalyco/opencode/blob/af61279cc079a90a911258eea4d20790a4ad2ac7/packages/protocol/src/groups/mcp.ts#L27-L40) for that same instance. It rejects unexpected servers or failed states. Within sixty seconds it must observe exactly one connected server, verify the pinned CLI's listing via `--server`, confirm continued readiness and match the tool count in the fresh isolated log. It closes stdin, requires clean exit and checks that the listener is gone. Each control or bridge run starts inside its own empty, offline Bubblewrap namespace. Only a disposable OpenCode lease is created. Upstream passes that password in the environment, which local subprocesses can inherit. There are no Formola grants, user credentials, model sessions, tools invoked or shared-service fallback in this path.

**December 19 qualification** used baseline `22c7b4d`, Rust 1.100.1, `cargo build --locked -p formola-cli --features powers` with debug symbols disabled and the pinned Linux executable. The bridge SHA-256 was `f2101c5ef5f3743cb2bc0dc9548864bc00df2089a507dda09868dbc6abc1ba8e`. Timings include OpenCode startup on a shared host. They do not measure Formola tool latency.

| Check | Single-tool control | Two-tool Formola bridge | Exit |
| --- | --- | --- | --- |
| Original command, fresh complete repeat | Standalone empty at 25,104 ms, first shared empty | Standalone empty at 21,093 ms, first shared empty | 42 |
| Private lease, first pass | 12 empty, 3 pending, ready at 27,833 ms | 12 empty, 3 pending, ready at 37,552 ms | 0 |
| Private lease, second pass | 12 empty, 3 pending, ready at 41,406 ms | 16 empty, 2 pending, ready at 32,885 ms | 0 |
| Negative consumer | One tool, ready at 24,850 ms | Substituted `/usr/bin/false`, refused | 42 |
| Final private lease | 10 empty, 2 pending, ready at 24,959 ms | 11 empty, 2 pending, ready at 23,356 ms | 0 |
| Final negative consumer | One tool, ready at 17,176 ms | Substituted `/usr/bin/false`, refused | 42 |

An earlier run of the original comparison also printed both cold failures. Editing the shell file during that run invalidated its exit status. The table uses the complete untouched rerun. For the final probe the namespace check additionally requires only the loopback interface and teardown requires connection refusal. In a separate offline namespace the locked Python MCP 1.26.0 and Node MCP 2.4.0 probes verified the real bridge catalog and denial responses. The deliberately broken Python verifier exited 42.

**Gate M is unmet.** This establishes a bounded route for private discovery. The original single-shot command still exits its private process before readiness and requires an upstream change. No authorized OpenCode conversation ran. Isolation across conversations, provider exposure and approval, denial, cancellation and receipt verification through the actual client remain unqualified. Do not advertise CL27 or issue a session grant.

## Review changes and compatibility

- Machine hello contains issue identifiers, so it checks the original revision before responding. The reader now owns correlation ID uniqueness once for the pipe. Stop shuts down the supervised socket directly, including a blocked read or write. The five-second request clock includes partial-frame assembly. A late cancellation withholds successful snapshot data and discards a pending proposal. A confirmed write remains inspectable by receipt. Idle supervision still wakes for expiry and proposal review. Loopback TLS waits for descriptor readiness instead of polling the store and verifying certificates every ten milliseconds.
- GitHub checks expiry and the trusted cancellation flag around authorization, scrubs retained secrets on disconnection and marks the bearer header sensitive. Reject changed visibility before sending, conflicting branch names and completed or canceled Start work targets. Verify the returned ref, draft identity, empty body, target and state. A failed preflight read frees the post slot. An ambiguous send still fences it. Page scans now process one provider page at a time. A manual status change before the first observed PR baseline survives catch-up. Repository inventory checks the total across pages and rejects nested or oversized labels before retaining rows.
- The GitHub ledger restricts files and parent directories to private Unix locations, checks the three-table layout, and stamps an application ID and schema version 1 transactionally. Existing private unstamped ledgers keep their tables and receipts. The previous adapter reads the same table layout. Before migration stop writers, verify ownership, make a private backup and restrict permissions on existing files and directories. Never create a replacement to bypass a missing or rejected ledger. First reconcile outstanding remote effects. Other operating systems need an equivalent private-file boundary.
- Publication accepts closed HTTPS replies. Duplicate fields or conflicting rejection evidence leave the attempt unresolved. A second initial badge preview cannot publish over an earlier confirmation. Badge existence and expired-copy pruning use SQLite predicates. The pre-send generation check invalidates a permit after an intervening local or enrollment write. The immutable preview, receipt names, wire digest and journal format stay unchanged. Cancellation, time and separate journal decisions are still checked before dispatch.

## Repeat the local checks

Use the locked build, pinned SDKs and disposable directory in [Powers checks](../../integrations/powers/CHECKS.md). These observations use Linux x86-64 6.18.64, GNU userspace, a shared four-core cgroup, Git 2.56.1 for repository operations and /usr/bin/git 2.47.3 for supervised commands, Rust 1.100.1 (20ddd0171), Cargo 1.100.1 (3acc79c0c), Python 3.12.14, MCP 1.26.0 and Node 24.22.3 with MCP client 2.4.0. The review tree uses 73cc1d421a6c1c57967314159ed94f35e34a6588 for the new store generation API. The baseline uses fd4e1fc. Use separate targets when reproducing. Run outside a live client session. Retain no homes or credentials.

```sh
export CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0
python3 tools/check.py --graph
cargo build --locked -p formola-cli --features powers
export FORMOLA_TEST_BRIDGE="${CARGO_TARGET_DIR:-target}/debug/formola"
cargo test --no-fail-fast --locked --all-features \
    -p formola-powers -p formola-publication -p formola-github -- --include-ignored
cargo clippy --locked --all-targets --all-features \
    -p formola-powers -p formola-publication -p formola-github -- -D warnings
python3 contracts/machine/v1/check.py
python3 contracts/extensions/probes/controller.py "$FORMOLA_TEST_BRIDGE"
python3 contracts/extensions/check_mcp.py "$FORMOLA_TEST_BRIDGE"
status=0
python3 contracts/extensions/check_mcp.py "$FORMOLA_TEST_BRIDGE" --broken || status=$?
test "$status" = 42
node "$probe_directory/check_mcp.mjs" "$FORMOLA_TEST_BRIDGE"
python3 contracts/extensions/probes/controller.py "$FORMOLA_TEST_BRIDGE" 600
python3 contracts/extensions/probes/measure.py "$baseline_cli" "$FORMOLA_TEST_BRIDGE"
bash contracts/extensions/check_opencode.sh "$FORMOLA_TEST_BRIDGE" "$verified_opencode" --lease
bash contracts/extensions/check_opencode.sh "$FORMOLA_TEST_BRIDGE" "$verified_opencode"
```

Set `probe_directory` to an isolated copy of the locked Node probe alongside its installed dependencies. The shell sample expects the Python SDK environment on PATH and both prebuilt executables. The OpenCode check is a separate failing compatibility gate. For the hosted fixture use the [local staging procedure](../../integrations/publication/README.md) with the same target directory. The release transport remains closed.

### Check what the controls caught

Twelve new regression checks failed on the starting product code. For a baseline comparison copy the individual cases and their synthetic provider fixtures into the original tests. Exclude new-API tests such as the added OAuth cancellation hook from that baseline only. The final run includes the full group. The starting broker returned approved identifiers after an intervening issue edit. The independent terminal probe launched a plugin that observed an unrelated inherited descriptor. On Linux the adapter now checks the kernel's close-on-exec flags before launching a tool, Git or plugin. A missing procfs fails closed. The host must still open unrelated descriptors atomically with close-on-exec. A hostile same-user host can race a preflight check.

Eight [GitHub adapter](../../integrations/github/tests/adapter.rs) cases failed. A changed repository audience allowed a branch write, an unapproved branch shape succeeded, a read completed after Stop, a manual choice was overwritten on initial catch-up, and a denied read left a post permanently locked. A queued stale device flow installed an expired approval, an inconsistent authorization response reached the vault, and a foreign SQLite database was accepted as a ledger. The [publication workflow](../../integrations/publication/tests/workflow.rs) accepted two initial badges. The [HTTPS client](../../integrations/publication/tests/https.rs) classified a malformed rejection as definitive. A definitive rejection can clear the only pending local record.

[Fixture V6](../genesis/fixtures.md) is split across the broker, writer and delegated-provenance tests. The new local sequence starts with title-only access, denies effects, then drops a progress response, recovers the post-comment revision from its receipt, replays exactly once and uses the recovered revision to request review. The next grant reuses peer identifiers. Inspect two distinct internal comment IDs and operation IDs, no prior receipt and the expected source. Other tests deny a fourth progress comment, changed intent, a second review and late approval after Stop. The separate profile for a shared or second enrolled device remains disabled. Verify multi-device propagation, later downstream refusal, real suspension and interruption on target hardware before opening it.

## Hand off the supported calls

- Keep sessions off until explicitly requested on an installed, trusted device. Build the CLI with `--features powers`. Use [the supervised command example](../../integrations/powers/README.md), [machine v1](../../contracts/machine/v1/README.md), the [MCP catalog](../../contracts/extensions/tools.json) and the [independent terminal driver](../../contracts/extensions/probes/controller.py). Discovery works without a grant. Use a trusted controller for peer binding, exact preview, expiration, per-edit confirmation and Stop. Never allow a peer to use the local v2 request API.
- For native embedding use `Preview::prepare`, `disclosure`, `approve`, `stop_handle` and `serve`. Keep the separate `Channel` responsive to cancellation. `CommandPreview` binds the supplied plan and `Sessions` owns the worker. Observe only approved effects via `access.observe`, with `access.receipt` for same-grant reconciliation and trusted `Workspace::delegation_log` for local recovery after Stop. A stale response requires a new review. A lost mutation reply is uncertain until confirmed. Reuse the identical intent under its original op only while that grant remains active.
- Keep GitHub activation unavailable until a trusted host supplies and verifies enrollment, the separate approvals, private ledger and vault. See [the exact device calls](../../integrations/github/README.md). Keep hosted publication disabled outside the fixture. A verified client can preview only the selected copy, review the exact digest and use `confirm`, `unresolved`, `reconcile`, `resume` and `withdrawal`. Never infer that a timeout canceled a remote effect. A new badge and automatic refresh require their own review. See [the device example](../../integrations/publication/examples/hosted_fixture.rs).

### Check the joined result

The reviewed integration sources and extension probes at da7c54b26f36693881a9c9d3a8ea9eaf7f3df52d also appear as identical Git trees in ee4ea491fc554dfdf81675d89f06441ad9971ca2. Reconstruct the measured source by applying that integration patch to 73cc1d4. The early 55-test group passed. The final suite has 58 Rust checks, comprising 20 GitHub, 19 Powers, four publication HTTPS checks and 15 publication workflows. Both opt-in consumers ran. The CLI grant, inherited-descriptor refusal, plugin, Git worktree, schema, Python MCP and Node MCP checks passed. The deliberately wrong Python consumer returned 42 as required. Formatting, affected links and the offline graph check passed. Full Clippy on 73cc1d4 stopped at a collapsible conditional in store pages. That conditional is collapsed in the joined tree. Checking all three owned packages directly with `--no-deps --all-targets --all-features -- -D warnings` passed.

One parallel run of the final suite produced 57 passes and one failure. The V6 test received `busy` creating a fresh workspace before issuing any broker operation. Repeating the unchanged group passed all 58. The store dropped the exclusive file lease and immediately reopened it shared. In a separate Linux check take an exclusive lock on a private close-on-exec file, fork a child held on a pipe before exec, close the parent descriptor and immediately try the shared lock on a new descriptor. With the child still alive this succeeded in zero of ten attempts. Explicitly unlocking before close succeeded in ten of ten. The process-control tests launch concurrent children. The result isolates a plausible kernel mechanism for the transient setup failure. There was no system-call trace of the original failure. The storage owner added an explicit unlock at installation handoff for the integrated rerun. The results here precede that store correction.

## Read the cost evidence

The [raw samples](machine-samples.json) include artifact and input hashes. Timings are diagnostic, with all outliers retained. These are unoptimized development executables with debug symbols disabled. Build caches contained dependencies. The VM was compiling other projects concurrently. No reboot, reserved core, released package, controlled network, charged process-group memory, physical energy or kernel wakeup trace was available. The W11 limits and the requirement for isolated runs on target hardware remain unchanged.

The full CLI includes the optional Powers feature. `formola-before` is the initial product. `formola-after` includes the integration fixes and updated store. `formola-final` also locks the standard streams once on discovery and moves the tool catalog and result trees into the reply without two conversions through the JSON literal serializer. No wire schema changed. The debug CLI sizes are 9,738,904, 10,317,176 and 10,310,032 bytes respectively. The combined increase includes the changed core and store.

[The probe](../../contracts/extensions/probes/measure.py) opens each CLI once, keeps the OS cache, then alternates first position at every pair. Each round measures 100 launches and 100 exits per binary. Each fresh ungranted process negotiates MCP on pipes, lists both tools, warms ten denied calls, times two more and disconnects. The result excludes inference, approved edits and third-party startup. Shutdown measures input close through Python's bounded process wait and includes poll granularity. CPU is the child user plus system time including initialization and all calls. Memory is the child Linux VmHWM sample just before close. The runner is outside those two numbers.

The preliminary ten-launch diagnostics are kept separately. Rounds 1–3 compared the starting and intermediate builds. Median child CPU rose 10.8%, 19.8% and 20.5%. A separate alternating 100-pair control using only `--help` took median child CPU 5.786 and 6.092 ms. The installed controller was never started in these cases. The registration lookup is bypassed for ungranted MCP discovery. Rounds 4–6 repeat the comparison against the final binary. The table pools 300 launches, 600 denials and 300 exits per binary. Use the median, nearest-rank p95 and maximum in that order.

| Observation | Starting product | Final binary |
| --- | ---: | ---: |
| Launch through catalog, ms | 46.343 / 154.004 / 309.700 | 40.869 / 178.482 / 484.106 |
| Denied call, ms | 1.264 / 13.814 / 93.299 | 1.165 / 16.049 / 345.645 |
| Shutdown, ms | 4.144 / 30.439 / 107.726 | 4.111 / 25.287 / 91.020 |
| Child CPU, ms | 12.298 / 26.784 / 43.953 | 12.112 / 32.573 / 103.601 |
| Child VmHWM, KiB | 5,200 / 5,252 / 5,312 | 5,418 / 5,508 / 5,636 |

Several tails grew over 10%. Denial medians alone ranged from 0.123 to 2.401 ms on the same starting binary. In the head-to-head seventh round the final binary used 136 KiB less median high-water memory than the intermediate one, and median CPU was 13.673 vs 13.382 ms. Isolated savings cannot be inferred from those wall times. The source change removes duplicate tree allocations independently of host scheduling.

### Check scheduler sensitivity

Repeat the same three pairs under `taskset --cpu-list 0` for both the harness and child. This constrains migration without reserving a core. Rounds 8–10 yielded the following pooled values. The starting and final binaries were unchanged.

| Observation | Starting product | Final binary |
| --- | ---: | ---: |
| Launch through catalog, ms | 22.912 / 91.728 / 361.946 | 20.985 / 79.926 / 144.078 |
| Denied call, ms | 0.037 / 3.818 / 32.636 | 0.035 / 1.108 / 42.989 |
| Shutdown, ms | 2.330 / 15.005 / 76.782 | 2.540 / 18.011 / 113.679 |
| Child CPU, ms | 8.334 / 16.319 / 87.067 | 8.185 / 15.347 / 72.734 |
| Child VmHWM, KiB | 5,206 / 5,260 / 5,316 | 5,368 / 5,484 / 5,508 |

The apparent launch and denial tail regressions did not repeat with affinity. The shutdown tail increased by 20% in this series. The changed broker wait interval is absent on this ungranted path. Both versions close on pipe EOF. Poll granularity, cgroup throttling and concurrent work confound attribution. No timing limits are relaxed. Recheck these tails in a quiet W11 release build.

### Check the publication client

The Rust client and three staged workers ran against synthetic Miniflare services with a rejecting outbound fixture. An independent driver checked exact destinations and credential digests, initial policy, a lost write, status reconciliation, update, withdrawal, badge and account removal, including public reads and final 404s. These private local probes do not cover live TLS.

In ten alternating pairs, launch the two `workflow` test executables with `--exact daily_badge_limit_and_next_day_refresh`. Use fresh temporary data, monotonic time through process exit and Linux wait4 accounting. Each run changes statuses across 12 hourly attempts, checks the daily limit and verifies publication on the next day. Median elapsed time was 7.114 s (4.244–15.964) initially and 7.742 s (5.117–11.554) with the new store and client. Median CPU was 1.395 s (1.012–2.167) and 1.348 s (1.227–1.917). Reported high-water memory was 9,856 KiB on both, potentially dominated by launch overhead. This small integrated fixture cannot isolate the two removed full-state reads per unchanged dispatch or prove large-workspace publication costs.

### Check quiet grants and Stop

Use the independent terminal driver and a real controller plus stdio peer over the temporary Unix socket with one synthetic issue. Commit a granted review, confirm exact replay and refusal of a stale read. Keep the grant open for 60 seconds to settle. Sample Linux process CPU ticks, per-thread voluntary context switches, PSS and VmHWM at the edges of a 600-second interval. Time Stop through both exits. Reopen receipts and check that exactly one review committed. The starting and intermediate binaries were measured once each. The subsequent two MCP-only changes bypass this machine path. The trials partially overlapped. No SDK, TLS service or external tool remained in the grant.

| Observation across both processes | Starting product | Revised broker |
| --- | ---: | ---: |
| Interval in seconds | 600.045 | 600.177 |
| CPU seconds at 100 ticks per second | 1.06 | 0.28 |
| Average share of one core | 0.177% | 0.047% |
| Voluntary context switches | 2,929 | 597 |
| Switches per second | 4.88 | 0.99 |
| Combined PSS in KiB, start and end | 6,986 / 5,381 | 7,593 / 7,609 |
| Sum of larger endpoint VmHWM samples in KiB | 11,460 | 12,256 |
| Single Stop through observed exits, ms | 199.417 | 55.187 |

The switch count is a scheduling proxy. It cannot prove the kernel wakeup ceiling. PSS depends on concurrent users of mapped pages. The summed high-water readings include shared pages and are separate from simultaneous private or charged memory. There is no idle service in the default CLI. Enabling supervision still consumes memory and runs an expiry check. Confirm the full client, active work, loss of focus, minimized operation, remote peers and external subprocesses on the target machine before claiming a product budget.
