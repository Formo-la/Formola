# Connect a native workspace

`FormolaProcess` is a Swift package with no graphical framework. Build the library before packaging a helper. Run `swift test --package-path apps/mac` for codec tests. From the root build `cargo build --locked -p formola-cli` then run `python3 tests/native.py` to exercise the wrong peer and two real children. Test launch is internal to the package.

On macOS embed the matching CLI at `Contents/Helpers/formola` and sign it with the expected team and identifier. Pass those build constants, the verified parent bundle, a private canonical data root and the selected UUID to `Session`. The initializer checks the helper's designated identity, protocol, version, features and schema digest. The executable cannot be substituted via PATH. Validate the complete signed bundle, its provenance and its installation permissions on a real Mac before distribution. Apple Security checks and directory watches are macOS-only. Successful Linux protocol tests provide no evidence about Apple signing or sandbox behavior.

Call the [one-shot setup operations](../cli/README.md) in a trusted process before connecting. Own one session per workspace on a serial background task. Share it across the workspace's windows. Keep all pending text, selection, operation IDs, base revisions and the old incarnation outside the process. Expose pending state until the typed receipt arrives. Select the generic `Value` result for extensible projections. Require a known case for any status before offering edits. Decode with
`KnownStatus` or explicitly match its raw values. A malformed frame, duplicate
object key or mismatched write receipt invalidates the session. Reconcile a
pending write after reconnecting.

```swift
let issue = try session.request("issue.get", ["key": .string("COR-128")], as: Value.self)
let page = try session.changes(after: savedCursor)
```

Use one `Invalidations` per consumer, consumed by a single task. Keep a `RegistryWatch` alive to route directory changes. Call `signal()` after receipts and on focus, resume and explicit refresh. No polling occurs. For each signal, read `workspace.status` and retain its cursor before refreshing a snapshot. Follow every change continuation and recheck the head before acting. Rebuild projections on `cursor_reset`. Preserve drafts on conflicts. Pass a thread-safe flag via `cancelled` to interrupt in-flight work. Reconcile `ProcessFailure.unknown` after opening a fresh compatible child with `receipt(for:incarnation:)`. A missing receipt is inconclusive. Retry the same operation only after reviewing the outcome. Never renew a grant automatically.

Call `finish()` and `close()` when the last user of a session closes. Keep the helper off while a shortcut is merely registered. Startup failure, recovery choices, file selection, window lifetime and every user-facing interaction belong to the shell. The renderer, signed pairing of packaged binaries, shortcut behavior, accessibility and Mac runtime measurements still need R, D and F review.

Start invalidations at `capabilities.changeCursor`. Apply each `changes(after:)` result and persist its `cursor` with the resulting projection. If `next` is present fetch the following page immediately. When `next` is absent keep the returned cursor as the baseline for future notices. A separate status query could jump over an intervening write.
