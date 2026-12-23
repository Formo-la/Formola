# Native host qualification

Scope covers the nonvisual Swift package and trusted CLI under [ARC-03 and ARC-04](../genesis/architecture.md), [API-01 through API-06](../genesis/contract.md), [DATA-08](../genesis/storage.md) and [UX-09](../genesis/design.md). The starting revision was `22c7b4dca5f06ec33927ee6e51dad22b2f7350b9`. The first host exercise used a sibling debug build with the draft and synthetic cleanup changes. Its `apps/cli/src` tree was `de3ac8241864982165e858b2f2d5a2fbb83389bb`. The [integration guide](../../apps/mac/README.md) describes ownership and recovery.

For the subsequent native worker, private kit, draft reconciliation
and archive tests, use the [native closure record](native-closure.md).
The checks below describe the earlier host baseline.

## Reproduce

Run in a checkout containing both the CLI changes and the package. The [driver](../../tests/native.py) creates a disposable data root with one real registration, gets a real handshake for the fault fixtures, and starts Swift tests. No preexisting workspace or account is needed.

```sh
cargo build --locked -p formola-cli
python3 tests/native.py
```

On x86_64 Linux with Swift 6.2.3, the first 14 tests in the three suites below passed. A second run against the joined debug CLI passed all 15 tests including local review of copy and Undo. The executable SHA-256 was `0a8af8729548e285c8feb609be85aea2a8ea781b8ff199c6bd3ed0630772dc69`. These checks use an internal fixture launcher. Swift builds independently. A package-only test without the launcher skips the real process cases.

| Evidence | Result and boundary |
| --- | --- |
| [Codec and shared fixtures](../../apps/mac/Tests/SessionTests/SessionTests.swift) | Checked schema digest, statuses, errors, nesting, duplicate keys and receipt identity. Exercised two real sessions, staleness and recovery. |
| [Host setup and transfers](../../apps/mac/Tests/SessionTests/HostTests.swift) | Created ordinary and synthetic workspaces, paged the registry, selected, negotiated and verified. Active and stale sample removal failed. A reviewed current removal succeeded. JSON Lines and SQLite copies refused overwrite and reopened separately with preserved issue content and new identity. |
| [Transport](../../apps/mac/Sources/FormolaProcess/Child.swift) | Adversarial peers changed a negotiated limit, omitted cancellation, sent trailing setup bytes, closed after input or stalled. An interrupted partial frame closed the channel. After a complete request the peer received a cancellation naming the outstanding call. Both the cancelled outcome and the competing successful receipt were exercised with controlled peers. |
| [Observation](../../apps/mac/Sources/FormolaProcess/Changes.swift) | Two local writes coalesced. A second open session added a third write. A rejected page retained its cursor. One-item batches resumed on a compatible session. Wrong workspace, altered cursor, inconsistent continuation and repeated event order were rejected. |
| [Draft integration](../../apps/mac/Sources/FormolaProcess/Draft.swift) | A composing title stayed provisional. Stale generation and pending discard failed. An absent receipt could not clear pending work. Closing after a committed update and before acknowledgment left its intent readable in a fresh session. Confirmation retained newer text. The second edit grouped with the first. A stale issue update preserved unsent text. Rust retains transition and receipt authority. |
| [Local review](../../apps/mac/Sources/FormolaProcess/Review.swift) | Compared Markdown and bounded history previews. A changed view prevented stale copy. Preparing one inverse alongside an unknown original preserved the workspace head. Explicit submission and identical retry returned the same revision. The adapter performs no clipboard or model access. |
| [Device preferences](../../apps/mac/Tests/SessionTests/PreferenceTests.swift) | A second store observed the exact sparse choices. Stale writes and cross-profile replacement failed. Reset changed only its own record. Unknown keys, invalid types, duplicate escaped names and future versions retained their input. A symlink and an overly permissive directory were refused. |

## Recovery and limits

One [process transport](../../apps/mac/Sources/FormolaProcess/Child.swift) bounds frames, deadlines and teardown. Setup has separate typed calls and checks a complete frame, EOF and matching process exit status. Session cancellation uses the existing control frame. Draft text stays on private stdin. A checkpoint requires a separate local invocation. Coalesce inputs off the interaction thread and await completion before controlled exit. The restart test separates dispatch from acknowledgment by closing the writer. It does not simulate power loss.

[Preferences](../../apps/mac/Sources/FormolaProcess/Preferences.swift) use separate per-profile records for graphical appearance, terminal and general switches. Each file wraps sparse version 1 values with a fresh generation. Cooperative writers lock the private directory, compare exact previous bytes, synchronize a new owner-only file, atomically rename and synchronize the directory. Read at most 8 KiB of stored preferences plus one byte to detect overflow. Refuse unsafe files. Reload after uncertain persistence. Switching a Power grants no access. Workspace commits and replication never carry these local records.

Apple signature enforcement, installation permissions, sandbox and file selection behavior, actual directory events, APFS failure behavior, accessibility, composition with system input methods, idle power and reference hardware budgets remain unverified here. Retain the [original release gates](../genesis/budgets.md). The tests exercise no product interface, real credentials or network service.
