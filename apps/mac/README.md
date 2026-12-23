# Connect a native workspace

`FormolaProcess` is a Swift library with no graphical framework or Rust build dependency. Run `swift test --package-path apps/mac` for codec and local preferences checks. From the root run `python3 tests/native.py` for [the complete host exercise](../../docs/qualification/native.md). It builds the programs it needs.

## Run the interface

The `Formola` app target is a SwiftUI and AppKit shell over this package. [The interface record](../../docs/qualification/interface.md) lists what it does, what stays unavailable and why. On a Mac with Xcode 16, run `cargo build --locked -p formola-cli` and `python3 tools/fonts.py`, then `FORMOLA_DEVELOPMENT_HELPER=$PWD/target/debug/formola FORMOLA_DEVELOPMENT_HOME=$HOME/.formola-development swift run --package-path apps/mac Formola`. To try sync as well, add `cargo build --locked -p formola-sync` and `FORMOLA_DEVELOPMENT_SYNC=$PWD/target/debug/formola-sync`. These variables exist only in debug builds. A release build requires the signed helper inside its bundle and opens no workspace until distribution supplies the team constant. `FormolaModel` holds the interface state and builds on Linux too. Run its journeys and, on macOS, the interface tests against a real helper with `TEST_HELPER=$PWD/target/debug/formola swift test --package-path apps/mac --filter 'ModelTests|InterfaceTests'`. Pictures of the real views go to `.local/evidence/mac-ui`.

The journeys through sync need two more programs: `cargo build --locked -p formola-sync -p formola-self-host --bins` with `TEST_SYNC_WORKER` and `TEST_SYNC_RELAY` naming them. Those that sign in also need [Formola's services on this computer](../../services/README.md). Put `node services/relay/journeys.mjs` in front of the same `swift test` command. Without them these tests are skipped.

### Review branch

Choose **Open a copy** on first run or through Workspace → New Workspace. Choose **Formola export** for the portable plain-text copy from Settings, or **Formola archive** for the [selected issues trial](../cli/README.md#evaluate-a-selected-backlog) and larger native archives. The file panel opens a separate local identity. A raw provider file needs evaluation with the CLI first. Keep the originals private. Check the workspace list after an uncertain result before repeating the import.

Decision 42 retains the compact starting sizes and lets the system resize the list, issue, separate issue and Trash windows. Settings → General → Colors follows macOS or keeps dark mode. Agent availability remains in More and Commands. It has no execution path in this build. These changes require the [Mac review checks](../../docs/qualification/interface.md#review-branch-changes) before release.

## Download a development build

Every change to the Mac app or engine on `main` produces an unsigned development build. Open the repository's Actions tab, choose **Mac development build**, open the latest successful run and download the artifact named `Formola-Development-<version>-macos-arm64`. With the GitHub CLI, `gh run download --repo Formo-la/Formola --name <artifact name>` does the same. It contains the app in `Formola-Development-<version>-macos-arm64.zip`, a server to try sync with in `formola-self-host-<version>-macos-arm64.zip`, `SHA256SUMS` and `DEVELOPMENT.txt`. Check the zips with `shasum -a 256 -c SHA256SUMS`, unzip the first and move **Formola Development.app** to Applications. It needs macOS 14 or later on Apple silicon.

The build is ad-hoc signed and not notarized, so macOS blocks the first launch. Open it once, then choose **Open Anyway** in System Settings, Privacy & Security. Alternatively, `xattr -dr com.apple.quarantine "/Applications/Formola Development.app"` removes the download mark. Do this only for a build you downloaded from this repository, after checking its `SHA256SUMS`.

A development build is not a release. It carries a "Development build" mark, keeps its workspaces in `~/Library/Application Support/Formola Development` and checks its bundled helper against the digest recorded when it was built. It has none of the production signing, custody, accessibility or release qualification. The version reads `0.1.0-dev.<run>`, with the commit in Settings.

To try sync on one Mac, follow the three steps in `DEVELOPMENT.txt`. They start the server on this Mac and open a second copy of the app, whose own folder comes from `FORMOLA_DEVELOPMENT_HOME`. That copy acts as another Mac. Use test workspaces only.

### Restricted staging builds

Only the manual **Mac development build** on `main` with `staging=true` and `staging_revision` matching the deployed commit uses the protected `formola-staging` environment. The workflow checks the configured service before building. A download grants no access. Public service addresses go into the bundle. Credentials and tester IDs stay server-side. The artifact `Formola-Staging-<version>-macos-arm64` expires after seven days. Verify `SHA256SUMS`, open **Formola Staging.app** and follow `DEVELOPMENT.txt` with invited GitHub accounts and test workspaces only.

The staging app has its own bundle ID, login keychain item and folder under `~/Library/Application Support/Formola Staging`. It ignores `FORMOLA_DEVELOPMENT_HOME`. Use another Mac for device enrollment. If macOS directs an invitation to another installed Formola build, paste that private link in **Join a Workspace** in the staging app. Never send a reply or enter a GitHub code requested by another person. The preview has the same ad-hoc signing and independent review limits as the local development build.

## Open a local session

Embed the matching CLI at `Contents/Helpers/formola` in the verified parent bundle. Construct [Installation](Sources/FormolaProcess/Installation.swift) with the bundle, constant expected signing team and helper identifier, and a private canonical data root. Check the signed distribution, provenance and installation permissions on real Apple hardware before distribution. The production constructor and file notifications require macOS. An internal test initializer accepts the fixture executable on Linux.

On a serial background executor, use `list(cursor:limit:)` to find registrations. Preserve unavailable entries for recovery. Follow each opaque continuation. Use `create(name:)` or `syntheticSample()` only on explicit action. Select a registration with `select(workspace:)`. Connect to the chosen UUID and require the saved incarnation. A connection rechecks the helper before launch and negotiates the [local v2 contract](../../contracts/local/v2). A different device, person or incarnation invalidates existing recovery context.

```swift
let session = try installation.connect(workspace: record.workspace,
                                       expectedIncarnation: record.incarnation)
defer { session.close() }
let status = try session.status()
let issue = try session.request("issue.get", ["key": .string("COR-128")], as: Value.self)
```

Keep one session per open workspace and share it across windows. Pass the complete intent and operation ID to `request`. Keep those inputs, base revision, known actor, workspace and incarnation outside the session. A capability advertises a possible operation. Rust checks authority and revisions on every command. Decode known statuses before offering edits. Confine any thread-safe `cancelled` callback to a fast flag check. A cancellation sent after a complete request can race a commit. The original receipt still wins. Call `close()` on the last release. A registered shortcut alone needs no child.

## Observe and recover

Use `session.invalidations.stream` from one task. The session signals after its own writes and closes the stream on shutdown. On macOS call `observeRegistry()` before the initial snapshot. It coalesces advisory registry and floor-file changes with receipt notices. Signal on focus, resume and explicit refresh. A notice proves no mutation. Verify `status()` before consequential actions.

Capture a baseline from `status().changeCursor` **before** reading a fresh projection. Start `ChangeFeed(session:cursor:)` from that cursor or the cursor persisted alongside an accepted projection. Omitting the cursor starts at the handshake. For each notice, call `catchUp(using:apply:)` on the same serial executor. Apply each page and its cursor together. Throw to retain the last accepted cursor. A false return requires another bounded batch. On `cursor_reset`, preserve the draft and rebuild with a fresh baseline. Substituting a later status cursor after the read can skip a concurrent edit.

On a broken pipe or uncertain receipt, retain the original operation and capabilities. `installation.reconcile(previous:operation:)` attempts one fresh, identity-checked connection and receipt lookup. A nil receipt remains inconclusive. Retry only the same operation with identical inputs after review. A failed restart needs explicit recovery. Preserve grants separately and never renew them automatically.

## Persist a draft

[Draft checkpoints](Sources/FormolaProcess/Draft.swift), copy review and Undo preparation share the session’s verified [trusted CLI](../cli/README.md). Bundle matching builds. The signed parent explicitly opts in at launch with `serve --stdio --device-v1`. Ordinary local v2 callers cannot request a draft. Recovery and review calls count against the same 65,536-frame session limit. Reconnect on exhaustion before going on. Capture input in memory immediately, coalesce background writes and wait for a durable checkpoint before leaving an editor. Input after the last successful checkpoint can still be lost on forced termination. Keep pending text visible through storage denial, contention and stale responses.

1. Read `session.settledDraft(issue:)` when an issue opens. It uses the private `resume` action in the matching installed helper. A save whose answer once got lost is settled there: confirmed from its receipt, or its text given back. `session.draft(issue:_:)` takes every other action. For first input provide a nil generation, and for further input the returned one. Supply the field, the exact text, what its writer saw there, the composition state and a decimal-millisecond clock through `.input`. An optional editing session UUID bounds typing groups. Half-written replies and changed comments go through `.note`, each under its comment's identity, and leave with `.drop` once they are sent.
2. Use `commitDraft` with a fresh checkpoint and the actual trigger. Rust decides whether the field is ready. For a newly armed operation Swift submits the identifiers only. Rust checks the generation and dispatches the saved bytes under the private draft lease. An obsolete token fails with `stale`: read the draft again, show both texts and never store over what another window or copy of the app left there. A refused save gives its text back to the draft. A successful confirmation can leave newer text unsettled.
3. After `ProcessFailure.unknown(operation:)` that helper is gone. Reopen the same workspace and start again with step 1. Nothing is resubmitted by itself, so the next pause saves the text that came back. Use `.escape` for one field or explicit `.discard` for a draft with no pending write. Before a window closes or the app quits, wait until the draft has everything. [The Mac's model](Sources/FormolaModel/Typing.swift) does all of this for one open issue, and [its journeys](Tests/ModelTests/TypingTests.swift) show each case.

## Review local text and Undo proposals

[Local review](Sources/FormolaProcess/Review.swift) stays inside the trusted host. Pass the original issue revision and view sequence to `copyPreview`. Omitting `historyLimit` requests Markdown. An explicit limit from 1 to 100 requests the broader Copy for AI text. Review the exact text, provisional markers and history truncation before any clipboard action. On stale input obtain a new review. Neither preview accesses the clipboard or a provider.

For each selected issue keep the confirmed original operation and reserve a fresh Undo operation. Pass up to 100 independent intents to `prepareUndo`. Each result carries the matching intent and either a proposed inverse or a reason it is unavailable. Reconcile an unknown original. Review available commands, persist their parameters and submit them separately through `request`. Track each receipt. A changed revision or Trash scope requires another review. Undo cannot recall an external disclosure.

## Manage private files and preferences

Use `verifyStore` to check a registration. For an explicitly selected, canonical local file use `saveCopy` and `openCopy` with `.portable`, `.archive` or `.backup`. The archive option uses the large-workspace transfer codec. All formats are sensitive plaintext. Rust refuses overwrite and opens a separate workspace with new identity. These file transfers have a ten-minute deadline. A helper may report `Failure.outcome == "unknown"` after publishing a file, for example if the directory sync fails. A lost or malformed acknowledgment raises `ProcessFailure.unknown`. In either case check the registry and selected destination before repeating an action. For deliberate sample removal resolve pending drafts, obtain the reviewed status, close all its sessions and call `removeSample(reviewed:)` with that exact status. Never refresh a stale confirmation automatically.

Keep a separate, private, canonical per-profile configuration directory with mode 0700 outside the workspace root. Use [DevicePreferences](Sources/FormolaProcess/Preferences.swift) factories `.appearance(in:)`, `.terminal(in:)`, `.general(in:)` and `.profile(in:)`. The last keeps the name and color offered to a new workspace, this Mac's name and the address of an own server. Load a snapshot, edit a typed copy of `values`, then `save(_:replacing:)`. A stale snapshot requires a fresh choice after reload. Reset only the chosen record with `reset(replacing:)`. Omission inherits current defaults. General switches start off and convey no grant. Store no credentials, shortcut registrations, resolved system values, workspace identities, accounts or access policy here.

A malformed snapshot falls back to defaults until explicit reset. A newer version disables all writes to that record. If storage fails, keep safe session values, leave issue work available and reload before retrying an uncertain outcome. Refresh on focus or a change signal. The shell owns platform accessibility constraints, shortcut registration and focus preservation. Linux tests cannot qualify any of those interactions.

## Work with encrypted sync

`SyncWorker` runs one action of the private worker at a time and asks its
`SyncDialogue` for everything only a person can decide. Each call holds its
thread, so use a dedicated queue. Call `finishInterrupted` once at start.
[The boundary](../../docs/qualification/native-closure.md) and
[its custody](../../docs/qualification/custody.md) are separate from the
general helper. Local protocol sessions carry none of the sync secrets. Run
the joined journeys with `python3 tests/native.py`. They use in-memory
storage and a server on this computer.

A signed release uses `SyncWorker(signed:)`. A preview build uses the
development keychain item, for test workspaces only.
