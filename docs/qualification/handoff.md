# Interface integration contract

**Consume the app and helper together from main.** Claude owns creative design and interaction. Start from the [native journeys](interface.md), [saved views](#saved-views-integration) and [tracker](resume.md). Use synthetic workspaces. Production distribution and the other [qualification gates](simplification.md) remain separate.

* Rust owns validation, permissions, filtering, order, pagination, counts, view persistence and [removable creation defaults](../genesis/views.md#creating-inside-a-view). The SQLite and browser adapters select candidates and supply checked rows. Keep domain decisions out of views, machine projections and TypeScript. Request missing semantics through the shared contract. Preserve the narrow machine scopes.
* Mac already implements the editor, tabs, pins, recent views, capture and board. Reuse `ViewsModel` for identity, drafts and save conflicts, `ViewDefinition` for editing, `WorkspaceModel` for result lifetimes and `groups` or `boardColumns` for presentation. Never filter loaded pages, total their rows or infer completion from an empty page. Resume paused text searches explicitly. Use `parentKey` and `plan.list` item `plan` for badges and nested progress. An older helper may lack parent badges and creation suggestions. Only the legacy plan path needs per-item reads.
* Use [portable roles and native mappings](../genesis/design.md#resolve-roles-once). Preserve keyboard commands, VoiceOver names, system appearance, native text input, focus, density and reduced motion. Keep platform controls native. Match the [existing journeys and gates](interface.md) when extending a host. Do not expose unavailable actions or turn synthetic evidence into product claims.

## Build a matching set

Build the app and helper from the same checkout of `main` containing the [consolidated implementation](resume.md). Use [the adoption profile](../genesis/README.md) with [Bible 6.1.0](../../governance/README.md), [AGENTS.md](../../AGENTS.md) and [the toolchain](../../rust-toolchain.toml). On Linux install a C toolchain, Python 3.12 with the versions below and the pinned Rust toolchain with rustfmt and Clippy. The Cargo workspace builds selected local targets without installing a server, JS engine, MLS, agent or network client. A first locked build can fetch dependencies. Prepare caches before going offline.

```sh
python3 -m venv .local/validation
. .local/validation/bin/activate
python3 -m pip install jsonschema==4.26.0 psutil==7.2.2
python3 tools/check.py --graph
cargo build --locked -p formola-cli -p formola-store --bin formola --example independent
cargo test --locked -p formola-core -p formola-store -p formola-protocol -p formola-cli
cargo run --locked -p formola-core --example embedded
python3 tests/headless.py
python3 tests/qualification.py
```

* [CLI guide](../../apps/cli/README.md) has an executable create, select, edit and reopen example. Build `cargo build --release --locked -p formola-cli` for that path. Always set `FORMOLA_HOME` to a fresh private canonical local directory. Use `target/release/formola workspace sample --synthetic --json` there for [Core](../genesis/fixtures.md). Select the returned workspace UUID explicitly. Keep simulated observations separate. For import use the [Core file](../../crates/formola-store/fixtures/core-v2.jsonl). For scale use [the seed and commands](storage.md). Never seed into a user's workspace.
* Rust hosts can run the pure [embedded example](../../crates/formola-core/examples/embedded.rs) or own one [Workspace](../../crates/formola-store/src/lib.rs) per blocking thread. Run `cargo run --locked --release -p formola-store --example stored -- S` for the [in-process consumer](../../crates/formola-store/examples/stored.rs). The second path supplies durability, installation continuity and checked paging. The first needs a trusted host for authority, secure UUIDs, clock and persistence. A synthetic context never proves permission. Use only public validated methods. Keep SQLite, records, bindings, keys, rows and partial segments private.
* The [macOS package](../../apps/mac/README.md) owns the child and typed framing. Run `swift test --package-path apps/mac` and `python3 tests/native.py`, which builds the programs it needs. Keep one shared serial session per workspace off the interaction thread. Require the designated signed helper at its fixed bundle location on macOS. Stop and close on last release. Linux Swift process tests cannot certify bundle validation or filesystem notifications on Apple hardware.
* The [browser build](../../apps/web/README.md) requires Node 24.22.3, npm 11.19.1, the Rust Wasm target, wasm-bindgen-cli 0.2.130 and a local Chromium for tests. Run the following from the root. The build regenerates private bindings. Check and test those exact outputs. Keep the protocol manifest, digest, generated JS, Wasm and notices together.

```sh
cargo test --locked -p formola-web
cd apps/web
npm ci --ignore-scripts --no-audit --no-fund
npm run build
npm run check:source
npm run test:built
```

Use [openClient](../../apps/web/src/client.ts) in one isolated secure origin. The [real browser test](../../apps/web/test/browser.test.ts) exercises setup and requests. Consume the Effect-backed adapter through its public result types and dispose it on shutdown. An abort signal can stop outstanding work. Treat interruption around transaction completion as uncertain. Never fall back to in-memory persistence on quota denial. A browser workspace and a native workspace remain distinct. A portable transfer creates a fork. Broadcasts and focus events are invalidations, never authority.

### Working storage and recovery

* For a durable Rust host, prefer `Workspace::read_issue` and `Workspace::execute_command`. For a negotiated view use `Workspace::query`. Preserve history and receipts in the same installation. A returned view cannot substitute for a store. Use `Workspace::commit_pending` with the exact generation and operation. A successful receipt and failed private checkpoint acknowledgment can coexist. Check both.
* Only the signed desktop parent selects [the device envelope](../../apps/cli/README.md#internal-native-option) at launch. Match the helper and host. Use the private session for input, commit, copy and Undo review. Ordinary v2 and delegated clients cannot turn it on. On an unknown result keep the original operation ID even if no pending file is visible. Look up its durable receipt before any retry.
* Browser storage uses [IndexedDB v6](../../apps/web/README.md) under [decision 35](../genesis/research/browser-database.md#decision-35). Close old tabs before upgrading, preserve a verified portable export and keep the matching offline asset set. Older writers cannot reopen the upgraded origin. A missing or changed index blocks unsafe writes. Use the documented repair only on verified source data. There is no SQL worker option for product code.
* Current SQLite layout four includes encrypted replica pages and outbox count. For an older registered store, stop other clients and use `formola --workspace UUID workspace upgrade ABSOLUTE_NEW_BACKUP_PATH --json`. Retain the private verified backup. A lost response during file publication is uncertain even when the destination exists. Inspect it through the verified reader before retrying. Never overwrite it or its sidecars.
* Use `Workspace::export_archive`, `Workspace::import_archive`, `formola workspace export-archive PATH --workspace UUID --json`, `formola workspace import-archive PATH --json`, the Swift `.archive` copy kind or browser `DeviceClient.writeArchive` and `importArchive` for streaming v2 transfers. Text files are sensitive. A portable import is a new identity with no sender rights. Drafts need separate local handling. Check `storage()` and the result of `requestPersistence()`. Permission, physical quota and explicit limits can each prevent a browser transfer. For browser file output require exclusive writes to a new empty handle. Preserve the source on interruption and inspect the file after an unknown close. The `exportArchive` Blob fallback can retain the whole export. The [browser contract](../../apps/web/README.md) separates `compactIssues` for authorized offline maintenance from `rebuildDirectory` for a derived projection. It verifies the authoritative rows and prior root. Never delete the origin as a repair step.
* Keep `Failure.kind`, outcome, retry and recovery context through application decisions. Use `Words` at display. On an unknown write keep the exact operation and show Check again. Never repopulate a create field or submit a fresh command on that evidence. Use the engine to prepare conditional Undo for confirmed rows.
* On reopen call `Session.settledDraft(issue:)`. For a trusted installed host send `{"v":1,"action":"resume","incarnation":"…","issue":"…"}` via the private draft channel. The store owns the lease, current generation and receipt decision. It settles a save whose answer got lost from its receipt, or gives the text back. In the browser call `editDraft` with v1 `read`, then `commitDraft` with the reviewed `{action:"reconcile", incarnation, issue, generation, op}`. A pending result is retained. Explicit `action:"retry"` can dispatch that exact intent. A newer generation requires reinspection. See [drafts](drafts.md) and the [release-independent browser exercise](../../apps/web/test/browser.test.ts).
* Local scripts can use the [CLI](../../apps/cli/README.md). Use the [scoped bridge](../../integrations/powers/README.md) for delegated sessions. The trusted local process has separate authority. Use the [machine evidence and limitations](access-closure.md) before exposing discovery or any grant.

For native setup, use the app's `canonical(_:)` on the private directories after creating them. The helper and preferences agree on existing POSIX paths, including macOS temporary storage. Keep profile files separate from workspace data and pass user-selected transfer locations to the checked adapter unchanged.

## Session invariants

1. Use the [versioned packet corpus](../../contracts/local/v2/README.md) with the [contract](../genesis/contract.md). A one-shot setup is separate from `formola serve --stdio`. Send one UTF-8 JSON object per LF with a unique request ID, v2, method and params. Enforce 256 KiB including LF, maximum depth 16 and no duplicate members. Keep diagnostics off stdout. Start each child with `hello` carrying workspace UUID, `maxMinor: 0` and required methods. Check version, identity, incarnation, features and schema digest. The schema lists reserved operations. Only use a negotiated method under its current authority. Reject unknown required fields or unsupported semantics.
2. Anchor selection by issue UUID. Keep key, draft, base revision, actor, pending op and intent distinct. Use [the private checkpoint contract](drafts.md) for input, composition, session boundaries, commit triggers and receipt reconciliation. Await the checkpoint before closure. A checkpoint is local to one installation. A transfer omits it. Request `history` for the retained typing projection. Preserve unsubmitted text on a stale revision. Never clear later input on an earlier acknowledgment. Ask the domain for alternatives and a current revision before a resolution. Use previews for grouped deletion and restore. Do not reconstruct a plan by merging visible pages.
3. Request `issue.list` with the original query, including explicit nulls, and follow `next` through short and empty pages. For a separate `issue.count` start without an item cursor. Follow its own token until `counts` is present. Never sum pages. Render unknown totals as pending. On `cursor_reset` discard that traversal, preserve pending input and restart. Show `matchedAlternative` only for a provisional match. A retained Trash row can expose `recovery` with local Unix seconds as decimal strings for `deletedAt` and `eligibleAfter`, either nullable, `retentionPending` and `state` of `restorable` or `conflict`. Eligibility is the earliest possible purge, never a promise of wall-clock erasure. Pending means an eligibility bound is unavailable. Even when present it requires separately trusted elapsed time. A transfer can restart local grace. Check the current deletion scope on restore.
4. Observe from the hello change cursor before populating the initial projection. Apply `changes.list` in order. Advance the stored cursor only with its associated projection. Follow every `next`. On invalidation, a receipt, focus, resume or refresh, catch up again. A reset or checkpoint requires a fresh snapshot. Keep a watcher or a pending change wait scoped to the client. Never use delivery of a notification as proof of commit.
5. Persist the exact submitted intent, incarnation and op together before sending a mutation. A matching local receipt means local durability only. Verify grouped child receipts. Use one cancellation control naming the original request ID on supported pipes. A lost result, crash, EOF or ambiguous commit requires `operation.get` on the same installation after a compatible reopen. Absence can race a writer. Reconcile before retrying the identical request. Never create a second op to resolve an uncertain first one.

| Observation | Required handling |
| --- | --- |
| Invalid, absent, stale or conflict | Preserve draft, validate input, reload current record or present the domain alternatives. Require a fresh decision for changed intent. |
| Denied, incompatible, unknown required status | Disable that action. Recheck scope and paired revisions. Never silently downgrade. |
| Busy, read-only, timeout, limit, cancellation | Keep work pending if outcome is uncertain. Use the negotiated limits, bounded retries only after reconciliation and explicit capacity recovery. |
| Storage damage, rollback or failed upgrade | Stop writes. Preserve database and sidecars. Use [verified repair, backup and fork](storage.md). Never reattach a restored backup as an enrolled member. |

## Trusted host actions

| Task | Native | Browser |
| --- | --- | --- |
| Open or create | [Installation](../../apps/mac/Sources/FormolaProcess/Installation.swift) and [Session](../../apps/mac/Sources/FormolaProcess/Session.swift) | [DeviceClient](../../apps/web/src/client.ts) from `openClient` |
| Local input and recovery | [DraftAction](../../apps/mac/Sources/FormolaProcess/Draft.swift), `Workspace::edit_draft` or trusted `formola draft` | `editDraft` then the explicit `commitDraft` trigger |
| Conditional reversal | [prepareUndo](../../apps/mac/Sources/FormolaProcess/Review.swift) or `formola prepare-undo` | `prepareUndo` |
| Selected text | `copyPreview` or `formola copy-preview` | `copyPreview` with optional `historyLimit` |
| Own text of issues deleted for good elsewhere, typed text that was never saved included | [Session.kept](../../apps/mac/Sources/FormolaProcess/Kept.swift) and `discardKept`, or `formola kept` | None. The browser doesn't sync |
| Device appearance | [Private native preferences](../../apps/mac/Sources/FormolaProcess/Preferences.swift) | [appearance](../../apps/web/src/preferences.ts) |
| Private links | [PrivateLink](../../apps/mac/Sources/FormolaProcess/PrivateLink.swift) after explicit local selection | `consumePrivateLink` then `resolvePrivateLink` in the selected workspace |
| Synthetic removal | [Native removal and recovery](drafts.md) | `removeSample` with incarnation and displayed head |

These are trusted device calls. Do not add them to an agent manifest or infer them from the v2 method list. See [the conditional action contract](embedding.md) and [native host checks](native.md). Use the reviewed head for copies, confirm each destructive selection and dispatch each prepared inverse as its own normal command. Treat an individual error as a retained outcome. The host supplies the gesture and presents results. Rust owns the decision. No automatic clipboard, publication or remote action follows a preview.

## Disabled boundaries

Do not use a helper pipe as a public listener or give a model the private registry. Local OS ownership and a mediated grant differ. The [optional access contract](../../integrations/powers/README.md) and [GitHub adapter](../../integrations/github/README.md) require their own controls. No live provider sign-in, durable token broker, general agent host, unconditional OpenCode discovery, remote account recovery, production key custody, public write or enrollment is approved. Keep the [sync implementation](../../crates/formola-sync/README.md) and [service probes](services.md) isolated. The one exception is the preview in the Mac app's development builds, for test workspaces under [decision 54](../genesis/decisions.md). `Launch.sync` in [the app](../../apps/mac/Sources/Formola/FormolaApp.swift) is its only switch, and no release build turns it on. No billing, signed distribution, TUI, resident app, creative design or platform approval is implied. Use the [design](../genesis/design.md), [handoff](../genesis/handoff.md), [language](../genesis/language.md) and [parity rules](../genesis/parity.md) only within the later authorized scope.

## Accounts and encrypted sync

Follow [decisions 53 to 71](../genesis/decisions.md) and the [current account handoff](interface.md#accounts-and-devices-after-dev85). Replay the [complete journey](account-journeys.md) including exit, refusal, recovery and return. Start at Account on a second device or at Sync on the owner's device. Use [the ordinary link](../../contracts/sync/README.md#invitation-links). The worker carries both messages. Preserve the review before authorization and the review before installation. Use the private request route only as an advanced alternative. Keep the live comparison option. Never turn a copied request or a sign-in into authorization. A person, an account, a device and a membership are four things. Never make one stand for another.

* **The engine** owns people, conflicts and the queue, for every host. `people.list` returns each person with name, color and open conflicts, and the eight `avatars` on offer. `person.update` changes only the caller's own name and avatar. Rows say which fields disagree. `issue.alternatives`, `comment.alternatives` and `person.alternatives` list the versions, and the matching write takes the `observed` value of what was shown. `workspace.status` carries the number of changes waiting and `sync.pending` lists them without their values. The browser has all of this except the queue, because it doesn't sync.
* **The worker** is the only program that opens group state, talks to a server or holds an account session. It runs one action and exits. After every action, also one that failed, read `status` before saying what happened. `change` names a device being added or removed, `keyLost` a newest copy nobody can open. [Its actions and answers](../../apps/mac/Sources/FormolaProcess/SyncProtocol.swift) are a private contract between one app and the worker built with it. The CLI has no sync commands and never links the crate. It gained two local ones. `workspace register` takes in a copy that joining or recovery wrote, and `workspace separate` keeps a copy that already left its group.
* **The Mac model** decides nothing the engine or the worker can decide. [`AccountModel`](../../apps/mac/Sources/FormolaModel/Account.swift) belongs to the installation and [`SyncModel`](../../apps/mac/Sources/FormolaModel/Sync.swift) to one workspace. Each long action is a [`SyncRun`](../../apps/mac/Sources/FormolaModel/SyncRun.swift) with a purpose, one question at a time and a way to stop. Show [`SyncGlance`](../../apps/mac/Sources/FormolaModel/SyncGlance.swift) and [`SyncWords`](../../apps/mac/Sources/FormolaModel/SyncWords.swift) as they are. They explain each refusal for what the person was doing. A run whose window closed goes on only with what was agreed. `outcome` tells how it ended.
* **The browser** has profiles, people and conflicts. Signing in, pairing and sync stay out of it until [SY-07](../genesis/replication.md) is met: its own origin, a reviewed delivery path and reviewed custody of keys.

Before wiring another host, run [the worker's journeys](../../crates/formola-sync/tests/worker) and [the model's](../../apps/mac/Tests/ModelTests) against [local services](../../services/README.md). Say "signed in" only for an account, "synced" only after this device's own check, and "removed" only once the owner's change is confirmed.

## Saved views integration

Follow [decision 49](../genesis/views.md). [FormolaProcess](../../apps/mac/Sources/FormolaProcess/Wire.swift) checks the extension ID and [digest](../../contracts/local/v2/manifest.json) independently of base v2. Use `engine.capabilities.supportsViews` for reading and additionally `engine.canWrite` and `engine.supports("view.put")` for writes. A missing or mismatched extension leaves the existing list usable. Other consumers should check `view.list`, `views.id` and `views.sha256` in hello. Upgrade readers and writers before sharing. Older builds can reject new fields.

### Native starting point

Import `FormolaModel` and `FormolaProcess`. Use [Engine.call](../../apps/mac/Sources/FormolaModel/Engine.swift) from an async operation with the selected workspace. These are independent reads. Keep the catalog for its names, revisions and presentation. Use the [actual helper round trip](../../apps/mac/Tests/SessionTests/HostTests.swift) in `testViewsAcrossHelperRestart` for the full save, close, reopen and receipt sequence.

```swift
let catalog: Value = try await engine.call("view.list")
let params: [String: Value] = ["query": .string("mine"), "limit": .integer(50)]
let first: ListPage = try await engine.call("issue.list", params)
```

The [workspace model](../../apps/mac/Sources/FormolaModel/Workspace.swift) uses `all`, `mine` and `urgent` when the extension is present. The preset Show Done switch adds only Done to the preset definition. A layout edit or save preserves that choice. Reserve flat flags for helpers without the extension. For a named view use `personal/<uuid>` or `shared/<uuid>` instead of `mine`. Use a separate request identity for each selection or inline draft. Apply it to refresh, pagination, overlapping replies and saved edits. Reset the item and count cursors together when the definition changes. Never append legacy flags to `query`. The preset All means open. Inline `{}` includes closed work. Use [the query contract](../genesis/views.md#contract) for nested predicates, hidden groups, up to three sort terms and their tie-breaker. A parent filter uses the recorded placement, even when the row displays as detached.

### Complete totals

A priority view needs no client scan. Read `first.counts?.byPriority` on [ListPage](../../apps/mac/Sources/FormolaModel/Records.swift). [The native integration test](../../apps/mac/Tests/ModelTests/JourneyTests.swift) exercises this against the actual helper. The [test requests](../../contracts/local/v2/view-pages.json) include nested filters, hidden buckets and multiple sort keys.

* When complete, `counts.total`, `open` and `byStatus` cover the whole selection. Priority grouping adds `byPriority` for urgent, high, medium, low and none, in that display order. Show one header per visible bucket across pages. Respect `hide` even when the count is zero. A flat list needs no group headers. Preserve the order Rust returned.
* Null `counts` is pending. Traverse `issue.count` separately with the same query. Check the selection identity and `viewSequence` before combining replies. An older preview helper can omit `byPriority` even with the same parameter digest. Keep the subtotal unavailable in that case and use a matching main build. Never synthesize totals from the loaded rows.
* Only status, priority and flat grouping are supported. Assignee and cycle are filters. Cycle can also order rows. Labels can overlap and due dates are presentation properties. Do not expose label, assignee or cycle groups or due-date sorting. See [the decision](../genesis/views.md#group-boundaries).

### Direct Rust use

[`query::list_pages` and `count_pages`](../../crates/formola-core/src/query.rs) keep separate opaque cursors and stop after an error. Each pull calls the normal authorized query operation once. Empty pages may still have a continuation. Stop pulling when the reader closes the view. Use [the embedded example](../../crates/formola-core/examples/embedded.rs) or [the SQLite consumer](../../crates/formola-store/tests/views.rs).

```rust
let mut pages = formola_core::query::list_pages(serde_json::json!("mine"), 50,
    |method, params| workspace.query(method, params, &|| false));
let first = pages.next().transpose()?;
```

### Behavior and boundaries

1. Fetch `view.list {}`. Use its preset keys as stable identities and localize built-in names. User names need not be unique. Use scope plus UUID for selection. Respect read-only mode and `canShare`. No new setup or default panels are required.
2. Send `issue.list` with `{"query":"mine","limit":50}` or one [inline definition's query](../../contracts/local/v2/view-pages.json). Reuse the existing summary, revision, provisional, alternative, count and opaque continuation handling. For named definitions pass the reference verbatim on every page. Supply only cursor and limit alongside it. Never resort a page or derive totals locally. On a new group, compare the group field to the preceding page's last visible row to avoid duplicate headers. Use `issue.count` with the same query and its own continuation when counts are pending.
3. Preview changes by executing the draft query inline. Keep the returned presentation separate from executable params. Respect platform text scaling, reading order and column affordances. A layout hint cannot authorize more data. Preserve unsupported hints when editing.
4. Use [the CLI examples](../../apps/cli/README.md#saved-views) for actual request shapes. Rust embeddings use `Workspace::query` and `Workspace::execute`. Browser clients use `DeviceClient.request`. Confirm only after durable receipt. Reconcile lost replies with `operation.get`. A stale write requires a fresh catalog and deliberate reapplication. Reload catalogs on activation, local save or a settings change. Personal changes advance local head without a shared history event. If deleted elsewhere, retain the unsaved draft and offer an explicit new copy.
5. Personal definitions belong to the bound person on this installation and stay out of portable copies and replication. Shared definitions are visible to all members and writable only by the owner device. Explicitly copy to share. Use a fresh view ID and operation ID. Each catalog holds at most 32 definitions or 16 KiB, with 4 KiB per definition. Send the complete definition on replace or explicit null on delete. A stale revision can reflect another edit in the same scope. Never retry against a new revision automatically.
6. Only trusted clients can query the workspace. Preserve the issue-scoped machine boundary. Test offline restart, stale edits, query changes during pagination, native accessibility and unsupported layout fallback. Maintain the [existing interface gates](interface.md). [Browser latency and launch qualification](runs/views.md#pre-merge-refinement) remain systems responsibilities. The development build includes the editor and matching helper. Distribution still requires W11.
