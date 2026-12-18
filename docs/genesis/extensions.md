# Use Powers deliberately

Settings lists GitHub, Agents, Plugins and Public API. Each starts off. Cycles are a workspace option alongside them. Selection exposes Start work and Agent even before configuration. An unavailable action opens its setup or explains the required installed client. It cannot invent a branch, authorization or running job. A local issue needs none of these capabilities.

| ID | Scope and reason | Required evidence before release |
| --- | --- | --- |
| EXT-01 D | Compose trusted Rust libraries directly. Isolate optional plugins and the assistant bridge behind narrow, versioned processes. Keep minimal builds small. | M inspect dependency graph, protocol denial and uninstall. H review installed code, notices and ambient rights. |
| EXT-02 B | Every disclosure and delegated effect needs bounded authority. Separate the permissions Formola enforces from what a local executable can do independently. | M test expiry, refusal, signal delivery, escape from supervision, partial effects and receipt recovery. H verify previews, Stop and attribution. |
| EXT-03 P | Connect one GitHub.com repository per workspace through device-held credentials. Keep repository processing off Formola servers. Automate only observed transitions. | M run the branch, event and outbound cases below. H verify the actual consent screens, bot identity, permissions and audience in a separately authorized test repository. |
| OBS-01 B | Ship without product analytics or diagnostic transmission. Even coarse event codes can reveal work. | M inspect traffic, package defaults, queues and logs during first run, failure, expiry and disconnect. H review all recipients and retention. |

All interfaces below are specifications. Use [local v2](contract.md), [record definitions](storage.md), [replication](replication.md) and [grant copy](language.md). Operation and permission citations refer to the [Power research register](research/powers.md).

## Connect a repository

### EXT-03 · Grant only the intended operations

Installing a GitHub App also trusts its operator. The operator can generate installation credentials within the granted repository permissions. The absence of repository traffic through Formola services cannot exclude that independent authority. Show the operator and actual permissions before installation.

1. Continue with GitHub. Use a separate repository GitHub App. Hosted account sign-in grants neither the repository Power nor private repository access. On Mac and terminal initiate the device flow only on explicit request. Show GitHub's verification destination, app identity and user code. Check origin, honor interval and slowdown, stop on refusal, cancellation or expiry. Verify the returned user ID. Require expiring tokens, serialize refreshes and replace both tokens in the OS credential store. On ambiguous rotation, revoke locally and reconnect. Never put secrets in arguments, logs, snapshots, exports or sync. See GH8.
2. Pick an installation and repository. Prefer installation limited to the selected repository. The token may reach other repositories shared by user and app. Show actual reach and enforce the chosen immutable repository ID on every operation. The owner device sets repository, base, branch pattern and status rules in encrypted settings. Every participating device needs its own local grant. Without an owner decision a member cannot replace the binding. A change of repository, visibility, owner, account, permissions or material rule scope pauses affected automation until reviewed. Use a new binding ID on replacement. Never redirect credentials.
3. Show the real permissions. Metadata read for selection, Contents read and write for the base and new ref, Pull requests read and write for discovery and optional draft creation, Checks read for summaries. Contents write permits changing files. Pull requests write allows more than opening drafts. Do not request Workflows write, Issues write or merge permissions to bypass a refusal. Show missing access or administrator approval and keep local work usable. See GH1 through GH6.
4. Set the two inbound rules, both initially selected. Explain that PR details enter the workspace and can be read by members without GitHub access. Require authorization to share this metadata. Show separate, initially clear choices for the outbound comment and check. Show exactly what each sends, who can see it and who will post. A repository connection alone authorizes neither. Finish only after saving the choices and verifying the binding.

The adapter runs on an installed device. Browser clients can display authorized synced links and offer an explicit handoff to the installed client for protected actions. Require the destination device to resolve the selection and recheck the grant. No background remote command channel. Do not display success in the browser without a receipt.

### Start work

Command+B on the Mac invokes `github.startWork`. The first sheet shows the issue, signed-in actor, assignment to the bound workspace person, In progress, repository, base, proposed ref and its audience. Explain that readers see the key and title words. Repository automation may run. "Don't ask again" covers this person, device, repository, base, pattern, disclosed fields and action only. It never skips a new destination, conflicted source, reassignment from another person or name collision. Changing the title after preview invalidates that preview.

- Default to `<login>/<key>-<first-two-title-words>`, for example `dev/cor-128-sync-conflicts`. Limit patterns to reviewed component choices with mandatory key. Lowercase ASCII, collapse runs outside `[a-z0-9]` in login or title to a hyphen, trim edge hyphens and omit empty title suffix. Keep the exact lowercased stable key. Reserve a slash and the full key first. Start with at most 16 login bytes and shorten title then login to fit 60 ASCII bytes. Use a reviewed safe alias for an invalid login. Validate the complete `refs/heads/` name per OS3 and show any changed name before sending. Never interpolate executable text.
- Persist a device-local intent before network I/O with op UUID, issue UUID, expected revision, grant, connection generation and exact request. Read the configured base ref and record its commit SHA. POST the new full ref at that SHA directly to GitHub. Never force, update an existing ref, install hooks or push code. On a response loss verify the exact ref and target. Matching bytes prove existence only. Without reliable attribution, ask whether to adopt the existing branch. Never silently choose another name or replay a disputed creation. Cancel offline attempts before sending and require renewed action after reconnect.
- On confirmation commit the link, assignment and status in one normal conditional command. If the issue changed, was trashed or the local commit failed, report the remote result separately. Preserve the pending receipt, reconcile local state and ask before reapplying against a changed issue. No automatic remote deletion. Surface the checkout actions as soon as branch identity is established.
- Copy checkout command uses a validated remote mapping and shell-safe ref, for example `git fetch origin && git switch --track origin/dev/cor-128-sync-conflicts` for a standard POSIX setup with that remote and no local branch. Copying does not execute. Open in editor uses a trusted device-only folder and editor mapping. Verify repository identity, pass the folder literally and distinguish opening the folder from switching branches. Offer setup if absent. Never export or sync these paths.

### Observe pull requests

Refresh on focus, reconnect, an active sync run or `github.refresh`, independently of sync enrollment. Coalesce bursts and avoid a sync feedback loop on adapter writes. No idle polling or webhooks. After a bounded run, keep prior data with last check time and explicit incomplete or stale state. Only an online connected device can observe new transitions.

1. Use authenticated REST `2026-03-10` over HTTPS. Fetch all states by exact head owner and branch. Validate head and base repository IDs, bound branch and configured base. Recheck already linked PRs by immutable ID and number even after branch removal. Reject forks, renamed or reused branches with ambiguous ownership and lookalike keys until reviewed. Never infer linkage from a title. Revalidate a retarget before continuing.
2. Complete pagination over the relevant branches, PRs and event histories, then compare against a fresh listing. Verify details and check runs against each head SHA. On disagreement, incomplete evidence or a moving page boundary, retain the last reliable projection and withhold automatic completion. Never infer a merge from disappearance, closure alone or a green check. No atomic multi-PR snapshot is promised.
3. Keep a row chip such as #482, a card per link with state, checks summary, diff counts and freshness, and one attributed transition in Discussion. Store repository ID, PR ID and number, issue ID, branch, base, head SHA, draft and merge evidence, source event identities and fetch time in the encrypted workspace. Revalidate before replacing newer evidence. A stale response cannot erase an observed merge. Counts describe observed check runs only. Show unknown for missing fields. Discard raw responses, review text and code.
4. Start with 30 seconds, 60 serial requests and 4 MiB decoded per response per run. Cap list pages at 50 entries. Resume a bounded scan with revalidation on a later trigger. Prioritize the selected issue and rotate remaining branches. Use authenticated conditional reads where supported. Space writes at least one second apart. Honor Retry-After and quota reset, otherwise back off at least a minute on secondary limits. Stop after three bounded read retries. Distinguish rate limits, access loss and unknown results. On actual revocation erase local credentials. Never request more authority automatically. See GH10.

### Apply a transition once

The trusted adapter issues an ordinary revision-checked status edit attributed to GitHub through the observing person. The store records the observation and conditional effect together, including suppressed decisions. Keep the event key through checkpoints, independently of the visible history cap. Each observer uses its own operation UUID. Never synthesize an authorization or reuse a foreign op ID.

| Evidence | Stable event key after repository ID, PR ID and issue UUID | Effect |
| --- | --- | --- |
| Newly opened PR including draft | Initial open keyed by immutable PR ID | Move to In review |
| Reopened PR | Reopen plus GitHub issue-event ID | Move to In review once for this reopening |
| Merged PR | Merge plus GitHub issue-event ID | Move to Done only when this merge leaves no linked open PR |
| Closed unmerged, checks changed, draft converted, head changed or page repeated | Record distinct source events when present | Update the card without moving status |

Compare complete event sets and actual PR state. If first seen after merge, record the earlier opening as historical and evaluate only the final transition. A close without merge cannot retroactively promote a prior merge. If the order across PRs is uncertain, offer the status choice. Switching a rule back on leaves previously consumed or skipped events consumed.

- Deduplicate by source event key and effect across devices. Preserve contributor operation tags for causal references. Merge equal observations as one logical effect with one rail entry. A later duplicate never applies a second status move. Resolve incompatible observations by a new read, never by fetch time.
- Carry the observed manual status tags and source event key with the automated change. A manual edit or Undo records which events it supersedes. A repeated or concurrent automation cannot displace it. Retain the observation as history per SY-02. On a stale local revision compare again, never blindly advance the expected revision. Preserve unrelated edits. Concurrent human choices still follow the normal conflict rules.
- When a manual edit lacks a current PR baseline, keep it on catch-up. Record the verified state as a new baseline and offer ambiguous moves for review. Only a distinct subsequent transition with evidence of that baseline can move it again. Avoid implicit resolution of conflicting status candidates. A successful move shows a toast with Undo for the local status subject to the current revision. Undo never changes GitHub.

W10 fixtures must deliver one opening twice on two devices, reverse the arrival of a manual edit and the automation, reconnect after a missed reopen, merge one of two open PRs, close the other without merging, and lose a page mid-scan. Verify counts, rail entries, history, current status and reversibility. In Core, COR-128 remains In progress after a manual choice following #482's opening. A later verified last merge can move it to Done.

### Publish only approved fields

These direct GitHub transfers are separate from [publishing a copy](hosting.md). Use one explicitly designated posting device per binding. Other observers never post on replay. Stop and reconcile outstanding work before a handover. Never auto-promote a replacement.

| Flow and trigger | Destination and data | Limits |
| --- | --- | --- |
| Start work | GitHub ref at the selected base SHA with user, key and title fragments as previewed | Readers, notifications and workflows can retain it. Local undo leaves the ref intact |
| Agent draft, only if granted | GitHub PR title as previewed, approved head and base, draft flag. Empty body by default | Repository readers see the changes and metadata. Recheck the remote head after the command pushes |
| Optional bot comment on link and approved field changes | GitHub PR conversation. Key, title, status, priority, assignee display name and direct Plan progress | Keep one app-authored comment. Update by verified ID. Escape Markdown and neutralize mentions and embeds |
| Optional informational check on each new head and approved status change | GitHub check run with stable name, issue key and status, head SHA and opaque external ID | Post completed with neutral conclusion. Update only that app's run for that head. Never set protection rules or claim merge availability |
| Optional open-count badge | Separate publication consent and destination per HOST-09 | Never edit a README or combine with repository authorization |

GH6 through GH9 govern bot identity. Require an independently trusted repository administrator's credential issuer for an optional dedicated GitHub App installed for the selected repository. It supplies a short-lived installation token over an authenticated protected channel to that device's vault. The issuer sees requester and repository identity and requested rights. It controls the app and could use its rights independently. Require reviewed issuer identity, terms, access removal and retention before connection. No issue payload goes to the issuer. Request single-repository tokens with only Pull requests write for the comment or Checks write for the check plus mandatory metadata. Verify scope, app and lifetime. Never ship or accept an app private key on a client. Without this setup leave the bot actions unavailable. Never substitute user authorship.

Bind each opt-in to the actual actor, repository, audience, fields, triggers and lifetime. Preview representative output and expose pending values. Pause on changed audience, policy, binding, conflicting fields or missing authority. Require explicit confirmation before disclosing a different person's identity unless already covered by an authorized sharing policy. Recheck before every dispatch. Repository readers, public visitors where applicable, subscribers and downstream automations may keep copies indefinitely.

Persist local intent and remote receipt IDs. Use a random stable marker for a comment and external ID for a check, plus expected app, repository, PR or SHA. These are reconciliation aids, never server-enforced uniqueness. Before any repeat, inspect by verified ID or page through matching results. A lost response, missing or duplicated marker, edited target or unknown prior writer blocks automatic recreation. Show confirmed, skipped and uncertain effects independently. Disconnect stops dispatch, removes local credentials and grants, and offers GitHub-side revocation. Local history, shared records, branches and prior posts remain. Reconnect requires review. A deleted issue stops automation. [Trash retention](storage.md) applies to its workspace records. A distinct explicit remote removal needs its own authority.

Defer commit association and one-way issue import. Neither is required for Start work. Revisit only with a separate mapping, ownership and disclosure review.

## Run a person's command

### EXT-02 · Authorize one session

The person sets the command on this device. For example, `agent --issue {id} --branch {branch}` takes the issue UUID and a validated branch, never arbitrary issue text in argv. Resolve executable and argument slots locally at setup. Show the absolute executable, arguments, version if known, working folder and optional digest pin. Require review for changed configuration or identity and block a pin mismatch. Never accept a command from a shared issue, repository, extension response or synced setting.

Use an installed trusted host on Mac or terminal. Require a trusted local repository mapping and accepted base commit. Preview a new branch such as `agent/cor-128-sync-conflicts` under the same length and collision rules. Reserve that branch locally in a new linked Git worktree. Check local and known remote collisions before creation and disclose stale checks offline. Never reuse another checkout, overwrite a branch or delete uncommitted work. Use controlled Git options with hooks disabled for host setup. Repository configuration, filters and shared Git data still require trust. Show the separate branch and folder after the session for inspection and deliberate cleanup. See OS3.

Present the same up-front list in both clients. Record a fresh device-local grant ID, principal, workspace, issue UUID and incarnation, expected revision, exact input projection, command, folder, branch, permitted methods and fields, destinations and expiry. With a line selected pass only that span at its reviewed revision plus disclosed identifiers and branch. Show that the branch can expose title words and offer a key-only suffix. Require an explicit expansion to add surrounding text. Invalidate the preview if the selection changed. A refusal sends nothing and starts no work.

> Formola gives this issue's text to your command. Your command controls where it goes next.

Name the selected text instead when appropriate. Explain that the executable has the person's OS access, potentially including other files, network, credentials and ordinary CLI use. It can send data elsewhere, change files and push independently. The grant limits Formola requests. Trust the executable before launch. No promised sandbox or downstream retention policy. If Formola itself contacts a separate provider, require the actual recipient, content, purpose, retention terms and a separate transfer decision. Omit that transfer if unresolved.

### Execute only the selection

Use `session.start`, `session.get` and `session.stop` on the trusted side. Never give the child this control channel. Start one directly supervised process group, literal arguments without shell evaluation, minimal reviewed environment and unrelated descriptors closed. Pass no Formola keys, GitHub App tokens, general CLI channel or database connection. Provide a private inherited pipe for session-aware tools. Plain commands can consume a reviewed projection on an explicitly configured input stream. Command output never grants authority or invokes methods.

| Broker method | Possible without another prompt inside this grant |
| --- | --- |
| `session.read` | Read the approved snapshot of this issue and Plan, or just the approved selection. No fresh context on demand |
| `session.progress` | Append a bounded progress comment to this issue's Discussion, attributed to the command through the person. Explain workspace visibility. Never copy raw logs automatically |
| `session.draftPr` | Ask Formola's GitHub adapter to create one draft with the exact approved fields, repository, base and session branch. The command pushes with the person's own Git credentials. Formola never pushes. Verify the remote ref matches the intended local commit, reject a conflicting head or existing PR and read back the returned draft and SHA. On uncertainty reconcile before any retry. A ref check cannot prevent an independent push during creation |
| `session.review` | Request only In review on this issue at the authorized revision. Never overwrite a new human choice. A later duplicate GitHub observation must not undo a manual override |
| `session.propose` | Present a proposed diff only. Never apply without separate authorization |

Deny anything unlisted or outside the granted subset. Always ask separately for Title, Description or Plan edits, any merge and anything outside this issue. Route to a separate trusted action where supported. Formola provides no merge method. A line-only grant does not implicitly include comments or GitHub. Treat all returned text as data. Bound each message and operation by [API-02](contract.md) and remaining time. Validate target, current authority, expected revision, field limits, expiry and cancellation on receipt and again before commit or external dispatch. Every write carries grant ID and operation ID with actor, effect and receipt. Record remote intent before dispatch. Own confirmed writes may advance the session revision. Pause on intervening changes. Retries with the same identity and payload return the known result or an explicit unknown outcome.

### Stop and verify

- Wall time starts at grant, includes queue and sleep and ends within 30 minutes. Use a continuous clock covering sleep and an independent supervisor. Fail closed on lost time evidence, restart, lost control channel, revoked access, deletion or expiry. Disable launch where supervision cannot be established.
- Show Working only after observed launch. Keep a visible Stop control and local live activity log. Drain both streams, strip terminal controls, escape markup and mask recognized credentials. Assume remaining output sensitive. Bound the in-memory log to 256 KiB per session, indicate omissions and discard on dismissal. Keep durable effects and minimal receipts separate. Only granted progress messages enter Discussion.
- On Stop first revoke broker access, cancel queued operations and close the pipe. Terminate the owned group, allow two seconds for graceful exit then force termination of remaining owned members. Guard against reused process identities. Reap and verify. Also clean up at normal exit. Report unverified termination, detached processes and external work that may continue. OS1 and OS2 explain why Stop cannot guarantee recall.
- Separate process exit, reported changes, confirmed writes and independent verification. Read back actual refs, draft, comments and status as applicable. Preserve confirmed effects on failure. List pending or unknown results and offer Check status. No automatic rollback, follow-on grant or completion inferred from stdout.

W10 must test wrong target, unauthorized field, malicious text, changed binary, denied access, sleep across expiry, no-protocol command, output flood, detached child, disposal during dispatch and duplicate operation after a lost reply. Verify zero new accepted broker writes after Stop and no second prompt for an unchanged preapproved draft on either client.

## Choose an extension boundary

### EXT-01 · Keep plugins local

Use linked Rust libraries for trusted code sharing the host's authority and release. An optional plugin is a headless process adapter. A private pipe permits independent tooling and crash containment at the cost of startup, validation and supervision. Reject a native plugin ABI because memory safety and compatibility would depend on every plugin. Reconsider Wasmtime only with an untrusted use case, defined imports, metering, isolation and a packaging budget. See [platform research](research/platform.md).

The local plugin list starts empty. Install manually by reviewed absolute path, digest, publisher evidence, license, version, declared operations and compatible adapter major. No scanning, marketplace, injected UI or resident worker. Recheck identity at launch. Disable on mismatch and re-review upgrades, grants and notices. Removal cancels outstanding work, removes grants and bindings and preserves committed history.

For a one-shot proposal, issue a separate single-use grant binding person, device, workspace, plugin digest, destination, exact IDs, revisions, fields and deadline. Apply the same OS trust, disclosure and process controls as EXT-02. Use a private working directory. Adapter v1 exchanges a hello, a projected selection and a single proposed diff over LF-delimited JSON. Apply API-02 parsing and reject extra messages. At most ten items, 256 KiB per frame, 16 KiB diagnostic budget, five seconds compute and a 30-second network deadline. Enforce resource limits where supported and disable tools requiring unavailable controls. Cancel hung children. Show each proposed change for separate confirmation. Use ordinary conditional writes, report partial receipts and verify before retry. These short limits do not apply to an agent session.

### Connect an assistant

Share offers `formola assistant --stdio` on a trusted installed client. The command contains no issue ID, secret or hosted destination. Use a local bridge over the Public API. Negotiate MCP 2025-11-25 and the tools capability at initialization, then expose only `issue.read` and `issue.propose` over newline-delimited JSON-RPC on stdio. Refuse incompatible versions, extra capabilities, arbitrary forwarding and unknown fields. Apply API-02 bounds and keep stdout protocol-only. See OS4.

Authorize a single live channel through a trusted local sheet or separate terminal, never the requesting stream. Identify the actual caller where verifiable. A self-declared client name proves nothing. Require explicit review of the local tool and possible onward disclosure. Choose and preview one issue or selection in the trusted UI. Bind EXT-02 scope and expiry to the channel. Without approval expose no workspace data. Map reads to that projection and edits to proposed diffs against its original revision. Each edit requires a separate human approval and current revision. Stop, disconnect or loss of supervision revokes access. Test replay from a second pipe, stale proposals, unrecognized tools and unsupported versions.

The [Public API](contract.md) is the local library, CLI and stdio contract. No hosted content API or device API keys. The person's own [clipboard copies](storage.md) need no delegated grant.

## OBS-01 · Collect no product analytics

No usage counters, analytics setting, diagnostic upload, support payload or telemetry retry queue. Keep local errors actionable without raw issue text or credentials. Verify release builds and dependencies with network capture and local-state inspection across normal use, failure and restart. Separate [necessary service operation](hosting.md), authorized sync, publishing, GitHub traffic and independent tool behavior from analytics. No secondary use. Any future diagnostic transfer requires a separate design covering purpose, minimization, recipient, consent, withdrawal, retention and failure.
