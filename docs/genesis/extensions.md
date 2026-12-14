# Extend without widening access

Default installs have no plugin discovery, Git dependency, repository link, cloud agent, analytics endpoint or sync requirement. Use the same issue operations and revision checks for every approved action. See [API-03](contract.md), [PRIV-01](../../governance/snapshot/chapters/privacy.md) and [EXT1 to EXT3 and PR1](research/platform.md).

| ID | Selection and reason | Acceptance |
| --- | --- | --- |
| EXT-01 D | Prefer ordinary Rust composition for trusted code. Use a versioned process adapter for optional tools. Avoid a native plugin ABI, injected UI, marketplace or universal guest runtime. | M graph and startup checks with all extras absent. H demand a real second use before expanding the protocol. |
| EXT-02 B | Require an explicit grant at each plaintext boundary. Separate proposal from execution. Model and tool choices cannot change authority. | M compare manual and delegated denials, test expiry, cancellation, limited fields and refused transfers. H inspect grant and receipt screens. |
| EXT-03 P | Offer explicit local Git association and one-way GitHub import as independent adapters. Ambiguous ownership can cause accidental publication or overwrite. | M test duplicate import, changed local title, missing repository, rate limiting, credential removal and restart. H inspect direction and destination. |
| OBS-01 B | Default to no analytics or diagnostic transmission. Minimize at source. Optional evidence must work without identifiers, detail or an available network. | M capture local state and traffic before and after consent, inject disallowed fields and network outage. H inspect retention and withdrawal. |

## Decide how to run a tool

| Choice | Benefit | Failure or cost | Decision |
| --- | --- | --- | --- |
| Linked Rust library | Typed direct composition and small call overhead | All code has host rights. Tied to the build and release. | Adopt for trusted consumers and internal adapters |
| Explicit process with pipes | Independent updates, language choice and crash containment | Launch cost, framing, OS access and supervision | Adopt for optional reviewed helpers |
| Dynamically loaded native module | Direct callbacks | ABI evolution, memory safety and full ambient access | Reject |
| Wasm guest in Wasmtime | Capability-oriented host interface | New runtime, resource metering, imports and packaging | Revisit for demonstrated demand for untrusted plugins |
| MCP bridge | Existing agent discovery conventions | Another protocol version, lifetime and permission surface | Defer. If needed, map a fixed tool list to local v1. Never relay raw requests blindly. |

First support an import helper that proposes field changes. A later formatter can read selected titles and propose labels through the same seam. Keep external tools headless. No direct database access through the extension interface. A local process running as the user can bypass application policy through other OS access. Trust installed local code explicitly. Refuse untrusted helpers until actual confinement is proven. A separate process alone cannot restrict filesystem or network rights.

### Register and dispatch

Register a reviewed executable by absolute path, recorded digest, publisher evidence, license, version, compatible adapter major and declared operations. Manual installation only. Verify identity at each invocation. Disable on mismatch or incompatible version. Re-review changed bytes, grants and notices on upgrades. Removal deletes bindings and grants, stops new work and preserves committed issue history.

The host supplies the selected records after its own access check. Bind a one-use grant to principal, workspace, tool digest, exact IDs or a bounded creation count, readable and writable fields, destination, expiration and whether execution is allowed. Use local IPC session state. Never pass general service credentials. Deny unknown fields and default to preview. A proposal carries expected revisions and a diff. Recheck authorization on dispatch and before every write. Keep a local receipt linking grant ID, op ID and changed fields. External content is data. Instructions in imported text cannot authorize actions.

Start one direct child per invocation, no shell. Use a minimal environment, closed unrelated handles and private working directory. Proposed adapter v1 exchanges a hello, one projected selection, then one proposed diff by LF-delimited JSON with API-02 parsing limits. Reject extra messages. Limit to ten items, 256 KiB per frame, 16 KiB discarded diagnostic budget, five seconds of compute and a 30-second network deadline. Supervise memory and child lifetime with platform limits where available. If limits are essential for a tool, do not enable it where unavailable. Stop processing on cancel, kill a hung owned child and verify prior effects before retry. The host applies each approved mutation individually. Report partial receipts. Reassess recurring startup costs before keeping a helper resident.

An agent with explicit local access can use the public library or CLI. For delegated work the trusted host brokers a narrower selection and limited operations. Do not give an untrusted model a general CLI. A remote model adds a distinct recipient. Show the actual provider, content, purpose and retention terms and require a separate send decision. If those facts are unavailable keep the task local. A returned patch remains a suggestion. Credentials and E2EE membership never transfer automatically. Follow [COPY-04](language.md).

## Associate a commit

The user selects a local repository and an issue. Resolve a selected commit through the installed Git CLI in that directory using `git rev-parse --verify --end-of-options HEAD^{commit}` for the current commit. Inspect only the selected object ID. Store an association in a device-local side table keyed by workspace, issue, local repository identity and full Git object ID with algorithm. Treat duplicate links as the same association. Display unresolved links if the checkout disappears. Offer relink and unlink. Do not alter refs, create hooks, push, derive status from branch names or include the path in exports or sync. Missing Git disables only that action.

## Import one GitHub issue

Choose a repository and issue number in workspace settings or Import. A local adapter performs one explicit inbound GET using a supported pinned REST version. Prefer unauthenticated public reads where permitted. Private access requires a separate per-repository, read-only Issues grant, displayed scope and an expiring protected OS credential reference. Confirm endpoint support and organization restrictions before enabling. Do not broaden scope automatically. No personal credential goes to the relay. Treat provider redirects, pull requests in issue results, unavailable fields and oversized text as explicit review or refusal cases. Show exact mapping and any loss before approval.

The provider owns the original. Import copies title and plain body, maps open or closed to open or done and offers labels within limits. Preserve local ownership of the copy. Show that sharing this copy can disclose private tracker content to workspace members. Bind the connection to one designated importing device per workspace. Store a device-local mapping from provider host, immutable repository ID and issue object ID to local UUID, source version or ETag, copied baseline and last applied revision. A trusted local integration host validates the source response and proposed projection. It passes a typed mapping update to the W2 store in the same transaction as the approved issue change. Keep baselines and credential references outside the proposal protocol. No helper can write the mapping directly. No remote writes, webhooks, polling or automatic status changes in v1.

On reimport issue a conditional GET when possible. Check source and baseline, ignoring repeats. Propose changes only. Show both versions when local fields also changed. Require fresh revision and human selection. A remote deletion or denied read never deletes local content. After device replacement, rebind explicitly and compare existing copies before importing. Local mappings cannot deduplicate independent imports on two offline devices. Explain that limitation. On rate limit honor Retry-After or reset guidance and stop. On revoked permission discard the reference and offer reconnect. Disconnect drops mapping and credentials after showing what stays local. Keep all failures independent of issue work.

## Count only with consent

PR1 illustrates how even ostensibly anonymous event payloads can preserve session context. The first release needs no analytics collector. To evaluate whether the intended task mix merits further research, pilot a local, opt-in weekly counter with explicit report sharing. Avoid claims about unique users, funnels, success rates or representativeness. No collection code runs before opt-in.

| Channel | Closed contents and purpose | Retention and control |
| --- | --- | --- |
| Optional usage | Exactly one UTF-8 JSON object of at most 256 bytes. Schema integer 1. Fields `created`, `searched`, `completed` count committed creates, submitted searches and transitions to done. Values only `0`, `1-4`, `5-19` or `20+`. Include all fields. | Local saturating counters for seven days, then erase. Settings > Privacy > Count actions defaults off. Turning off clears data and cancels previews immediately. |
| Optional diagnostics | Separate one-time preview, up to 512 bytes. Schema 1, surface enum, release major.minor and one reason from busy, quota, incompatible, timeout, unknown. Purpose is reproducing a reported failure. | In memory until dismissal or handoff. Separate consent even if counts are enabled. No background retry. |
| Service operation | Request processing and aggregate load, CPU, failures and capacity only as specified by [HOST-05](hosting.md). | No first-party request history. Provider metrics and recovery retention disclosed separately. Necessary for hosting only. |

Reject unsupported fields before serialization. No event sequences, free-form payloads, exact times, IDs, paths, names, issue text, raw errors, device details or secrets. Combinations and small counts can still identify a person. A recipient can see transfer time and network metadata. Proposed reports remain local until preview and explicit Send to a named support destination with a verified deletion policy. Keep Send disabled until that recipient can delete raw reports within seven days and aggregates within 30 days. Allow a local copy with a disclosure that recipients control further copies. Separate authorization and a new allowlist are required for richer reports.

Consent example for the local pilot. "Count issues created, searches and completions on this device for seven days? You can review the totals before sharing. Turn counting off to erase them." Offer Enable and Leave off equally. Never imply withdrawal recalls reports already shared. Failure to count or send has no effect on local receipts.
