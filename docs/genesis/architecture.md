# Share decisions across clients

## Choose the authority

One small Rust library interprets issues and commands. An installed workspace belongs to its local database. A browser has its own local copy. Remote collaboration adds a verified shared prefix and local overlay. Neither a shell nor the relay gets a second set of editing rules.

| ID | Decision and reason | Required evidence |
| --- | --- | --- |
| ARC-01 B | Use exactly one pure Rust authority for identity, validation, transitions, permissions, causal conflicts, plans, priority, cycles, matching, ordering and projection semantics. All interfaces must call it. Permit direct embedding. | M check imports, minimal artifacts, two embedded consumers and common decision vectors. H review API for leaked infrastructure. |
| ARC-02 D | Use stable Rust for systems work. Conventional workspace, feature isolation and OS controls keep costs visible. Existing Rust dependencies cover the needed roles. There is no demonstrated reason to revisit Zig for the engine. | M [build matrix](budgets.md) and graph checks. H reconsider only on measured target or interoperability failure. |
| ARC-03 B | Ship a separate, independently testable native frontend and local engine process. Use an explicit versioned contract so each can develop against fixtures. | M build separately, connect both to substitutes and then each other. H observe startup, crash and recovery. |
| ARC-04 D | Give each native session a private child over pipes. Let other trusted clients embed against the same writer protocol. A mandatory daemon adds discovery and service lifecycle costs. | M race child, CLI and embedding, test blocked pipes, child death, stale UI and restart. H confirm no exposed listener or hidden polling. |
| ARC-05 D | Web uses the same compiled domain with a browser-specific transaction adapter. Desktop process and filesystem assumptions cannot transfer. | M replay [contract](contract.md) fixtures across native Rust, Wasm and browser storage. H inspect durability disclosure and [delivery trust](replication.md). |
| ARC-06 B | Contain each adapter's dependencies, capabilities, data and failures. A fast local path must survive unavailable integrations. | M reject illegal graphs, substitute failing peers and replay [shared examples](fixtures.md). H independently trace calls, credentials, disclosure and failure. |

## Place the boundaries

The agent instructions, governance snapshot and Genesis documents already exist. The rest of this tree is a proposal. Create a package only when its work begins.

```text
AGENTS.md                  exact adoption pointer, commands, ownership map
governance/                lock and verified development-only snapshot
contracts/                 local/v2, delegated machine/v1, exports, relay, account and publication fixtures
Cargo.toml, Cargo.lock     stable workspace, resolver 3, shared lints and lock
crates/
  formola-core/            issue types, validation, policy, reducer, query semantics
  formola-store/           installed workspace API, SQLite, migrations, backups
  formola-protocol/        local envelopes, codec, version negotiation and errors
  formola-sync/            optional enrolled client, MLS state and relay transport
  formola-web/             narrow Wasm bindings to domain operations
apps/
  cli/                     formola-cli, executable formola, includes stdio mode
  tui/                     formola-tui, event loop and terminal restoration
  mac/                     Mac views and protocol client selected at gate R
  web/                     HTML, CSS, Effect, IndexedDB and cache lifecycle
services/relay/            Effect Worker, workspace Durable Object
services/self-host/        Rust reference relay, SQLite behind TLS
services/accounts/         Effect Worker and directory object, OAuth and admission
services/publication/      separate Effect Worker, copy records and public rendering
integrations/              device GitHub adapter, broker, assistant and optional peer adapter
tests/                     cross-process, compatibility, recovery and scale fixtures
docs/genesis/              project profile, research, decisions and briefs
docs/                      future verified task guides, runbooks and evidence
```

Migrations live in the store crate. Keep commands, IDs, permissions, validation, projection and query functions as modules until a real independent consumer needs a new crate. Put unit and integration tests with the owning crate first. Keep separate JS dependency roots and locks for browser and each hosted service for isolation. Use one compatible Effect family and the [TypeScript chapter](../../governance/snapshot/chapters/typescript.md) even for first-party tooling. Keep shared wire fixtures data-only.

```text
Compile edges (left imports right)
formola-cli  -> formola-protocol -> formola-core
             -> formola-store    -> formola-core
             -> formola-sync     -> formola-store + formola-core  [opt-in]
formola-tui  -> formola-store + formola-core, optional formola-sync
formola-web  -> formola-core
mac          -> private protocol client, selected UI and OS frameworks
web          -> generated Wasm adapter, Effect, Web APIs
hosted services -> Effect, isolated bindings, respective service schemas
self-host    -> HTTP and SQLite adapters, provider-neutral relay contract
optional peer adapter -> private delegated protocol client only
device broker -> formola-store restricted transaction API + formola-core
GitHub adapter -> domain commands, vault, GitHub API

Runtime and trust
[trusted device]                          | [remote infrastructure]
desktop UI ==private pipes== child        |
                             |            |
trusted embedding, CLI, TUI -+-> SQLite   |
optional local sync worker --+-> vault    | HTTPS encrypted frames
                             +------------|-> Worker -> workspace object
                             +------------|-> OR self-host relay, same contract
GitHub sign-in ---------------------------|-> account service <-> GitHub, directory
GitHub Power via local vault -------------|-> GitHub, granted repository effects
one-grant peer adapter <------------------|-> authorized remote peer, disclosed fields
private broker -> supplied tool           |   tool may use OS files and network
Publish after field preview --------------|-> isolated publication origin, plaintext
                                          |   public readers, images and badges
[browser origin] HTML + Effect + Wasm -> IndexedDB
                 trusted delivered code, independent workspace, local first
```

Service access is separate from workspace trust. The [account service](hosting.md) authorizes discovery and capacity. Relay routing uses opaque credentials. Only the verified [group transition](replication.md) grants decryption. Keep account sessions, relay credentials, local repository grants and publication management tokens separate. No relay object, publisher or login service gets a workspace key. No plaintext issue lookup crosses those interfaces. Public rendering reads the deliberately exported projection only. Browser-delivered code remains an endpoint trust decision.

The library, CLI and desktop helper have no remote listener. The sole proposed inbound delegation path is a separately activated [device adapter](access.md) with its own process, verified peer and expiring authority. It terminates at the broker and cannot forward arbitrary local commands. A trusted linked library already runs inside its caller's authority. Distinguish both from a narrowly mediated [tool session](extensions.md). Stop closes that session's grant. An external process can have wider authority.

The optional worker is a bounded invocation of a sync-enabled engine, not a resident daemon. Keep the store ignorant of MLS types. Expose a narrow internal transaction surface for opaque protected records, verified changes and cursor compare-and-swap. Keep secrets and network calls out of ordinary commands. A minimal build opening an enrolled workspace must preserve the outbox and unsupported extension records or refuse writes. Never disable safety by feature selection.

Use the [Rust rules](../../governance/snapshot/chapters/rust.md) for naming, visibility and errors. Proposed checks include `cargo check --locked -p formola-core`, `cargo test --locked -p formola-store` and `cargo build --locked -p formola-cli --no-default-features`. The CLI includes local operations and serving without optional features. Default workspace members are core, store, protocol and CLI. Check the real minimal dependent separately to expose feature unification. Resolve each optional target alone and together. The Mac project compiles with contract fixtures and a fake child. Packaging alone brings in the chosen helper.

## Enforce ownership

ARC-01 and ARC-06 apply even if every component uses Rust. The diagrams describe baseline packages. A process alternative replaces an embedding edge with a narrow protocol client. Review the graph again at [gate R](work.md). Do not put the engine into a desktop view. Keep access through the child even with a custom renderer.

| Owner | Inputs and authority | Deny and exercise |
| --- | --- | --- |
| W1 core | Validated value types, candidate state, context, explicit IDs and time facts in. Pure decision or typed rejection out. Verify supplied identities against domain rules and membership facts. | No OS APIs, wall clock, entropy, environment, filesystem, threads, UI, DB drivers, transports, auth providers, hosted, agent or TypeScript runtimes. Reject a transitive target-only edge too. |
| W2 installed and W7 browser stores | Own durable records, allocation serialization, locks, format and migrations. Call W1 within the transaction. Use its comparator and predicate as the reference for indexed queries. | No unreviewed paths, embedded network, policy triggers or divergent sorting. Inject abort, corrupt index, quota and rival writer. Compare rebuilt rows with a full core scan. |
| W3 public codec and entry points | Check framing and shape. Authenticate OS context and workspace in the host, derive current effective rights, intersect delegation and submit to the store. | No trusting actor fields, unchecked FFI memory, DB handles on the wire or authorization by visibility. Break the pipe during commit. |
| W4, W5, W7 and future views | Own focus, drafts, translation, rendering and device preferences. Thin bindings only convert bounded values, ownership and errors. Pass through approved operations. | No reducer, permissions or alternative merge algorithm in views, Wasm glue, SQL, plugin, AI or Worker. Exercise stale caches and misleading client hints. |
| W8 sync and W9 relay | Verify device, causal evidence and cryptographic state on endpoint. Feed authenticated edits through W1. Relay enforces only service rules. | Reject tampering, fork, outage and full queues. Keep local commands and pending records available within disk limits. |
| W12 admission and W13 publication | Separate bindings, origins, sessions and namespaces. Enforce service authentication, capacity and withdrawal on their own records. Serve only an approved export. | No shared secrets or issue derivation. Disable either service, try a token from another and compare the ordinary offline path. |
| W10 integrations | One device adapter per effect, scoped credential and deadline. Gate external calls before dispatch. Feed proposed facts to W1 with rechecked rights. | No ambient grants. Kill, stall and flood a tool. Refuse AI, network and vault access. Verify local recovery with adapters absent. |

Start with a module. Split out a crate for independent consumers, a smaller dependency graph or a separately enforced capability. Require a real trust, deployment or lifetime boundary for a process or service. Record the reason and measured cost. Wire dependencies at the owning entry point, close on session exit, give caches an explicit owner and invalidation event. No shared mutable package globals, singleton runtime authority, layer cycles, catch-all utilities or general framework from similar-looking code. Share semantics and fixtures first.

For MA-02 the trusted broker owns grant generation, stop control and a restricted writer handle. Bind the optional network adapter to that broker over a dedicated inherited channel with one authenticated peer context, no raw local v2 forwarding. Both are sensitive endpoints. Treat the adapter as trusted to authenticate the peer and protect the disclosed bytes. The writer independently checks the grant and delegates domain decisions to W1. Keep grant state transitions serialized through the commit boundary. Persist debits with the effect. A stop during commit may require reconciliation.

A child limits crash propagation and frames bound buffering. Same-user processes can still access files and compete for resources. An embedded panic can kill the caller. Never unwind through FFI. Specify buffer owner, maximum length, release and error mapping before adding any foreign ABI. Prefer the versioned process over a stable native ABI promise. On uncertain commit follow [receipt recovery](contract.md). Keep the failed capability off until its own verified restart. No automatic grant restoration.

## Run the desktop session

1. Locate a signed sibling helper by bundle-relative path, check identity and executable version. Do not search the current directory. External clients explicitly choose a trusted installed executable. Use `formola serve --stdio` for ordinary local v2. The signed desktop parent launches [the matching helper](../../apps/cli/README.md#internal-native-option) directly with `formola serve --stdio --device-v1` for private checkpoint and review actions. Keep private parent pipes, minimum environment, no inherited unrelated descriptors and no socket. The option selects a local protocol and confers no additional OS permission. One child per open workspace session, shared by its windows. The app selects a registered workspace by UUID through the handshake. A path belongs to local setup, never an untrusted per-call argument.
2. Negotiate [local v2](contract.md) before opening for edits. Time out startup after five seconds with Retry and draft access. On mismatch explain the update required. Never silently fetch or migrate. The frontend holds view state and drafts, the child holds transactions. Drain both output channels independently. Keep diagnostics redacted. Limit queues and honor slow readers.
3. Invalidate on own receipts and use advisory workspace-file change notifications with coalescing. Recheck the head on focus, resume, before actions and on explicit refresh. A missed notification can leave an old view. Revision checks remain definitive. TUI refreshes after commands or user refresh. Local commands require no network. With sync enabled enqueue a bounded run on the events in SY-01. Coordinate a single runner per workspace with transactional generation checks. Never hold a storage write transaction across I/O.
4. On broken pipes preserve drafts, show uncertain writes and look up their operation IDs in a fresh compatible session. Offer explicit restart after a failed automatic restart. On last close stop accepting work, close input, complete or roll back transactions, drain output and reap the child. After a bounded five-second grace period terminate only the owned child. Parent death should close pipes. Recovery tests must cover mid-commit loss.

5. ARC-04 allows one explicit exception for Quick capture. With it enabled the app retains the registered shortcut and minimal routing state after the last window closes. Keep no idle child or sync loop. Show the panel from another app, launch the helper for commit and handle uncertain writes through the same receipt rule. Restore prior focus on dismissal. Active delegated work must finish or be explicitly stopped before teardown. On Quit or disable unregister the shortcut. A collision leaves ordinary capture available and offers remapping. Keep-on-top changes the chosen window only. Test sleep, multiple sessions, key conflict, screen lock and disable during capture. See [evidence](research/platform.md) and PERF-03.

## Fit the platform

Start installed library, CLI and TUI on Linux x86_64 and macOS arm64. Prioritize macOS 14+ arm64 for desktop quality. Prototype Windows x64 for CLI and TUI after pipe, locking, console and packaging tests. Defer other native shells pending demand and accessibility measurements. Initial browser validation targets current Chromium on Linux and Safari on macOS at a recorded version. Phone means the web client on a phone browser. Add recorded iOS Safari and Android Chromium devices before claiming phone support. Enrollment requires W7 delivery, storage and pairing gates even when a workspace is already listed. Retain offline local access on refusal. See [toolkit decisions](research/interfaces.md) and [platform evidence](research/platform.md).

Use semantic browser controls and one Effect runtime for interaction. Use an isolated worker for costly scans and Rust Wasm calls when measured. Keep the read, synchronous domain transition and queued writes within the active IndexedDB transaction's callback turn. No awaited unrelated work inside it. An adapter wraps the whole transaction and reports its completion or abort exactly once. Share data fixtures and pure decisions, adapt storage, input, identity and resource ownership to the host.
