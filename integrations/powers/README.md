# Supervised access and local Powers

Build `cargo build --locked -p formola-cli --features powers`. This adds the terminal controller, private stdio bridges and manual, one-shot local tool launch. The ordinary CLI and the Rust domain require none of these. There is no background listener or model service. The test target is Linux x86-64 with a trusted local Unix account. Keep these features disabled on unvalidated targets.

Read [the access contract](../../docs/genesis/access.md), [command and plugin boundaries](../../docs/genesis/extensions.md), [machine v1](../../contracts/machine/v1/README.md) and [the local v2 contract](../../docs/genesis/contract.md). A peer is a recipient. It can retain, copy or forward any disclosed text. A program executing as the user can access other local data and credentials outside Formola. Approve only trusted code, repositories, hosts, recipients and retention terms. Where those facts cannot be established or where sandboxing is required, refuse launch. No Power may use the trusted CLI as its delegated interface.

## Foreground terminal

Use an unlocked owner workspace and an undisputed live issue. Get their UUIDs using the trusted CLI. Samples, forks, enrolled workspaces and non-owner bindings are ineligible. Enrollment would require a fresh verified owner cut. Connect a trusted supervisor and one client from separate processes on the same account.

```sh
formola access supervise --mode machine --workspace "$workspace" --issue "$issue" --peer "$recipient"
formola access --stdio
```

- The supervisor needs a terminal for input and diagnostics. Check the exact projection and recipient before typing `ALLOW`. Review the actual connecting bridge process and parent independently, then type the one-time challenge to bind that pipe. A supplied peer label or session name cannot prove identity. A mismatch must end the grant. On Linux the controller checks the OS peer UID and reports its PID.
- Default content is the title plus issue ID, key and revision. Add `--fields title,status,priority,body` to disclose those fields. Alternatively use `--selection 2..6` for only a nonblank byte span of the description with valid UTF-8 boundaries and the identifiers. The trusted display escapes untrusted content. Inspect the text itself for sensitive information.
- Machine access can additionally grant `--progress` for up to three member-visible comments or `--review` for one move to In review with explicit status disclosure. No comment or status grant attaches to a selection. Require `access.hello` and compare the schema hash. Use one bounded request at a time and drain the original reply after `access.cancel`. A local commit advances only the writer's permitted revision. It invalidates the initial read projection. Reopen with fresh review for new content.
- Type `STOP` to revoke. Terminal loss, disconnect, 15-minute expiry or restart ends access. Both directions share 512 KiB and 32 KiB frame limits including LF. Stop is independent of the 30 requests per rolling minute and 100 total. Each dispatch has a five-second deadline. A partial reply is an unknown outcome. With the grant still active, inspect `access.receipt` and retry identical intent only after confirmed nonacceptance. Afterward, use `formola access receipts --workspace "$workspace" --grant "$grant"` from the trusted side. Receipts cover committed delegated workspace operations. Independently approved edits use local operation receipts. External work needs its own readback.
- The current terminal binds under `$XDG_RUNTIME_DIR/.formola-pipes` with a fallback to the home directory when the runtime variable is unset. The directory is private. A stale socket fails closed after a crash. Verify the supervisor is gone and ownership is correct before removing that socket. Keep the session dedicated and avoid concurrent or pooled consumers.

## Assistant and OpenCode

Start the controller with `--mode assistant`. Configure the client to run the verified absolute executable with literal arguments `assistant --stdio`. The [two static tools](../../contracts/extensions/tools.json) negotiate MCP 2025-11-25 over JSON-RPC. Discovery without a supervisor reveals no workspace information. Each read needs a fresh challenge on the trusted side. A suggestion returns `proposal_only`. Inspect it, then type `APPLY` followed by its fresh ID in the supervisor while the channel is still active, or `STOP`. A selection-only suggestion supplies `patch.selection` to replace just that span. Never submit hidden surrounding text. Tool success, process output and client metadata confer no rights.

[OpenCode configuration](../../contracts/extensions/opencode.json) targets the separately installed 2.6.3 application with a reviewed single-session profile. Replace the example absolute path, check effective config precedence and plugins and reserve the normalized names `formola_issue_read` and `formola_issue_propose`. Use a dedicated instance, literal local command, legacy protocol, no pooling or Code Mode, fresh confirmation and a sanitized environment. Do not infer readiness from a cached catalog. Stop the supervisor and remove the dedicated profile afterward.

The [isolated probe](../../contracts/extensions/check_opencode.sh) pins the Linux binary digest from [the client study](../../docs/genesis/research/opencode.md). Three disposable Bubblewrap runs used a synthetic Git project without model calls, credentials or external networking. Each standalone listing and initial shared listing returned no configured servers. After 20 seconds one shared listing still returned empty. The other two showed Formola connected, including the run with the complete CLI. Cold readiness and reliable private-instance tool execution remain open. Keep OpenCode support unclaimed. Use the independent MCP probes to verify actual tools.

## Local sessions and plugins

A terminal reads one compact JSON object from a canonical, absolute owner-only file of at most 16 KiB. Keep it outside the repository. Supply locally reviewed values. Verify every binary, license and publisher out of band. Never accept command configuration from synced content or a project.

```sh
formola session start --command-file "$plan" --workspace "$workspace" --issue "$issue" --peer "$recipient"
formola extension run --installation-file "$installation" --workspace "$workspace" --issue "$issue" --peer "$recipient"
```

The [command plan and installation record](src/process.rs) have closed fields. A command plan specifies `repository`, full commit hash `base`, unused absolute worktree `destination`, new lower-case `branch` starting with `agent/` and the issue key, canonical absolute `executable`, SHA-256 `digest`, literal string array `args` and Boolean `plain`. Only complete `{id}` and `{branch}` slots expand. The host runs `/usr/bin/git` with hooks, fsmonitor and network protocols disabled. Review repository filters and shared Git metadata separately. Known origin collisions are checked locally and may be stale. No push, checkout reuse or worktree deletion occurs. Inspect the worktree and branch afterward, including after an error.

A plain command consumes a single snapshot on stdin. A [session-aware command](../../contracts/extensions/session.json) uses the inherited LF pipe, with up to 2 MiB bidirectional traffic, 256 KiB frames, one in-flight request, 30 requests per rolling minute and 100 total. `--plan` additionally discloses the previewed immediate child IDs, keys, revisions and titles, at most 100 in one page. Check the exact payload. `--progress` and `--review` have the same scope as machine access. The maximum session is 30 minutes. A selection does not include Plan, progress, status changes or GitHub. Proposal approval is always separate.

A [plugin](../../contracts/extensions/plugin.json) installation includes `path`, `sha256`, `publisher`, `license`, `version`, `major` equal to 1 and `operations` equal to `["plugin.propose"]`. No automatic discovery. The CLI approves one target. An embedding host may bind at most ten reviewed targets, each with a separate grant. One hello exchange precedes any workspace text. One reply may propose edits only to those targets. Five seconds for the whole exchange, 256 KiB per frame and 16 KiB stderr. Review each change separately. Revoke outstanding Stop handles on removal, configuration change or uninstall. Delete the private installation binding when no longer needed. Preserve committed history.

The child has a cleared environment, dedicated process group and private pipes. Logs show only redacted phases, receipts and the number of discarded diagnostic bytes. The broker discards arbitrary stdout and stderr. Stop closes admission, terminates the owned group, allows up to two seconds for the leader and sends a final group kill while the leader is still waitable. Reap the leader and report unverified detached activity. Changes outside the group, detached processes and external effects can persist. Never rely on this as isolation against hostile executables, path replacement by the same user, inherited non-close-on-exec host descriptors or independently used credentials. Embedders must close unrelated descriptors on exec and provide sole process reaping.

## Trusted interface owner

Use [`Preview`](src/broker.rs) to obtain the exact trusted disclosure. Only a local trusted decision may consume it into a `Broker`. Keep its Stop handle outside the requesting channel. Pass one private pipe and a trusted [`Channel`](src/transport.rs) to `serve`. On power disable, lost authority, endpoint or recipient change, cancel outstanding proposals and revoke the handle. The client must have no access to controller callbacks. Show commitments separately from suggested edits and from any independent remote verification. Keep exit and unknown outcomes visible until reconciled.

For commands use [`sessions::CommandPreview`](src/sessions.rs). Its disclosure binds the literal launch plan. After approval use the trusted `Sessions` object for the following local v2 subset. A generic server without that object must not advertise these operations.

| Local host operation | Bound fields | Result |
| --- | --- | --- |
| `session.start` via `start` | `grant`, `issue`, `expected`, `incarnation`, fresh `op` | Opaque `session` ID. Identical retry returns that ID. |
| `session.get` via `get` | `session` | Phase, one bounded event page, stop state and final process and local commitment evidence. |
| `session.stop` via `stop` | `session`, `incarnation`, fresh `op` | Admission closed. Recheck termination via `get`. |

`permit_draft` is off in the terminal. An embedding host may enable one exact reviewed [GitHub](../github/src/observe.rs) draft intent. Bind it to the grant before launch. Implement `Channel::draft_pr` to verify the bound workspace, revision, issue, base commit, branch and cancellation. The callback receives the peer op as a grant-local reference. Supply the repository, exact remote target, requested fields and internal durable operation ID independently. Read the approved local checkout's base and head independently. Pass those values and the seven-field broker record to `formola_github::Client::session_draft` via `SessionEvidence { broker, local_base, local_head }`. Use a fresh local workspace handle, the trusted intent, its device ledger and the cancellation predicate supplied by the broker. Debit and persist the external intent before dispatch. Check actual local and remote heads, existing PRs and resulting draft SHA. Return `Ok(())` only after verification. Return `Error::Uncertain` on ambiguous dispatch and reconcile under the durable intent. The broker never sends a second draft after uncertainty. No command may choose the repository, title, head or destination through a method payload.

## Device endpoint

The [optional adapter](src/remote.rs) requires the separate `remote` feature and a dedicated native device host. The ordinary CLI has no endpoint setup. Supply a protected signing key via `rustls::sign::CertifiedKey`. Pairing requires an explicit nonzero loopback address and port, dedicated CA, current CRL, exact independently verified server and client leaf certificates and a DNS identity. Directly signed leaves only. Use the verified pairing identity as the trusted machine preview peer. The adapter validates purpose, DNS, key match, validity and revocation, checks exact leaves, rejects credentials that would expire during the grant and rechecks before forwarding. TLS 1.3 only with early data, tickets and session resumption disabled. Three failed handshakes close admission. Successful admission consumes the listener. The private broker still enforces access.

The environment supports synthetic loopback validation only. Keep managed-network access disabled pending platform protected-key handling, isolated device packaging, verified network and revocation operations, supported-target review and current membership evidence. No wildcard listener, relay fallback, public endpoint or live integration is included. Revocation data must come from the trusted operator. A new CRL or identity invalidates the grant. No inference is made about unseen changes elsewhere.

See [verification](CHECKS.md) for reproducible checks and measurements.
