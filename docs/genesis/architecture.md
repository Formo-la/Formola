# Share decisions across clients

## Choose the authority

One small Rust library interprets issues and commands. An installed workspace belongs to its local database. A browser has its own local copy. Remote collaboration adds a verified shared prefix and local overlay. Neither a shell nor the relay gets a second set of editing rules.

| ID | Decision and reason | Required evidence |
| --- | --- | --- |
| ARC-01 B | Keep the domain independent of shells, providers, networking and persistence. Embedding must work directly. One reducer prevents divergent writes. | M check imports, minimal artifacts, two embedded consumers and common decision vectors. H review API for leaked infrastructure. |
| ARC-02 D | Use stable Rust for systems work. Conventional workspace, feature isolation and OS controls keep costs visible. Existing Rust dependencies cover the needed roles. There is no demonstrated reason to revisit Zig for the engine. | M [build matrix](budgets.md) and graph checks. H reconsider only on measured target or interoperability failure. |
| ARC-03 B | Ship a separate, independently testable native frontend and local engine process. Use an explicit versioned contract so each can develop against fixtures. | M build separately, connect both to substitutes and then each other. H observe startup, crash and recovery. |
| ARC-04 D | Give each native session a private child over pipes. Let other trusted clients embed against the same writer protocol. A mandatory daemon adds discovery and service lifecycle costs. | M race child, CLI and embedding, test blocked pipes, child death, stale UI and restart. H confirm no exposed listener or hidden polling. |
| ARC-05 D | Web uses the same compiled domain with a browser-specific transaction adapter. Desktop process and filesystem assumptions cannot transfer. | M replay [contract](contract.md) fixtures across native Rust, Wasm and browser storage. H inspect durability disclosure and [delivery trust](replication.md). |

## Place the boundaries

The agent instructions, governance snapshot and Genesis documents already exist. The rest of this tree is a proposal. Create a package only when its work begins.

```text
AGENTS.md                  exact adoption pointer, commands, ownership map
governance/                lock and verified development-only snapshot
contracts/                 local/v2, exports, relay, account and publication fixtures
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
  mac/                     SwiftUI and AppKit views, Swift protocol client
  web/                     HTML, CSS, Effect, IndexedDB and cache lifecycle
services/relay/            Effect Worker, workspace Durable Object
services/self-host/        Rust reference relay, SQLite behind TLS
services/accounts/         Effect Worker and directory object, OAuth and admission
services/publication/      separate Effect Worker, copy records and public rendering
integrations/              device GitHub adapter, tool broker, local assistant bridge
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
mac          -> Swift contract client, OS frameworks only
web          -> generated Wasm adapter, Effect, Web APIs
hosted services -> Effect, isolated bindings, respective service schemas
self-host    -> HTTP and SQLite adapters, provider-neutral relay contract
optional broker -> protocol client, private delegated subset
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
private broker -> supplied tool           |   tool may use OS files and network
Publish after field preview --------------|-> isolated publication origin, plaintext
                                          |   public readers, images and badges
[browser origin] HTML + Effect + Wasm -> IndexedDB
                 trusted delivered code, independent workspace, local first
```

Service access is separate from workspace trust. The [account service](hosting.md) authorizes discovery and capacity. Relay routing uses opaque credentials. Only the verified [group transition](replication.md) grants decryption. Keep account sessions, relay credentials, local repository grants and publication management tokens separate. No relay object, publisher or login service gets a workspace key. No plaintext issue lookup crosses those interfaces. Public rendering reads the deliberately exported projection only. Browser-delivered code remains an endpoint trust decision.

Outside the private app channel, Public API enables explicitly configured access to the same local commands. No remote listener. A trusted linked library already runs inside its caller's authority. Distinguish both from a narrowly mediated [tool session](extensions.md). Stop closes that session's grant. An external process can have wider authority.

The optional worker is a bounded invocation of a sync-enabled engine, not a resident daemon. Keep the store ignorant of MLS types. Expose a narrow internal transaction surface for opaque protected records, verified changes and cursor compare-and-swap. Keep secrets and network calls out of ordinary commands. A minimal build opening an enrolled workspace must preserve the outbox and unsupported extension records or refuse writes. Never disable safety by feature selection.

Use the [Rust rules](../../governance/snapshot/chapters/rust.md) for naming, visibility and errors. Proposed checks include `cargo check --locked -p formola-core`, `cargo test --locked -p formola-store` and `cargo build --locked -p formola-cli --no-default-features`. The CLI includes local operations and serving without optional features. Default workspace members are core, store, protocol and CLI. Check the real minimal dependent separately to expose feature unification. Resolve each optional target alone and together. The Mac project compiles with contract fixtures and a fake child. Packaging alone brings in the chosen helper.

## Run the desktop session

1. Locate a signed sibling helper by bundle-relative path, check identity and executable version. Do not search the current directory. External clients explicitly choose a trusted installed executable. Launch `formola serve --stdio` directly, with private parent pipes, minimum environment, no inherited unrelated descriptors and no socket. One child per open workspace session, shared by its windows. The app selects a registered workspace by UUID through the handshake. A path belongs to local setup, never an untrusted per-call argument.
2. Negotiate [local v2](contract.md) before opening for edits. Time out startup after five seconds with Retry and draft access. On mismatch explain the update required. Never silently fetch or migrate. The frontend holds view state and drafts, the child holds transactions. Drain both output channels independently. Keep diagnostics redacted. Limit queues and honor slow readers.
3. Invalidate on own receipts and use advisory workspace-file change notifications with coalescing. Recheck the head on focus, resume, before actions and on explicit refresh. A missed notification can leave an old view. Revision checks remain definitive. TUI refreshes after commands or user refresh. Local commands require no network. With sync enabled enqueue a bounded run on the events in SY-01. Coordinate a single runner per workspace with transactional generation checks. Never hold a storage write transaction across I/O.
4. On broken pipes preserve drafts, show uncertain writes and look up their operation IDs in a fresh compatible session. Offer explicit restart after a failed automatic restart. On last close stop accepting work, close input, complete or roll back transactions, drain output and reap the child. After a bounded five-second grace period terminate only the owned child. Parent death should close pipes. Recovery tests must cover mid-commit loss.

5. ARC-04 allows one explicit exception for Quick capture. With it enabled the app retains the registered shortcut and minimal routing state after the last window closes. Keep no idle child or sync loop. Show the panel from another app, launch the helper for commit and handle uncertain writes through the same receipt rule. Restore prior focus on dismissal. Active delegated work must finish or be explicitly stopped before teardown. On Quit or disable unregister the shortcut. A collision leaves ordinary capture available and offers remapping. Keep-on-top changes the chosen window only. Test sleep, multiple sessions, key conflict, screen lock and disable during capture. See [evidence](research/platform.md) and PERF-03.

## Fit the platform

Start installed library, CLI and TUI on Linux x86_64 and macOS arm64. Prioritize macOS 14+ arm64 for desktop quality. Prototype Windows x64 for CLI and TUI after pipe, locking, console and packaging tests. Defer other native shells pending demand and accessibility measurements. Initial browser validation targets current Chromium on Linux and Safari on macOS at a recorded version. Phone means the web client on a phone browser. Add recorded iOS Safari and Android Chromium devices before claiming phone support. Enrollment requires W7 delivery, storage and pairing gates even when a workspace is already listed. Retain offline local access on refusal. See [toolkit decisions](research/interfaces.md) and [platform evidence](research/platform.md).

Use semantic browser controls and one Effect runtime for interaction. Use an isolated worker for costly scans and Rust Wasm calls when measured. Keep the read, synchronous domain transition and queued writes within the active IndexedDB transaction's callback turn. No awaited unrelated work inside it. An adapter wraps the whole transaction and reports its completion or abort exactly once. Share data fixtures and pure decisions, adapt storage, input, identity and resource ownership to the host.
