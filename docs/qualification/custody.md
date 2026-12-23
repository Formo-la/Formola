# Bind encrypted sync state to the installation

W8 · SY-04, SY-06 to SY-08, PRIV-01 to PRIV-05, QA-07 · **Partial**. Baseline `22c7b4dca5f06ec33927ee6e51dad22b2f7350b9`. The [replica contract](../genesis/replication.md) requires an independent source of continuity. A matching database and ciphertext alone must never suffice to resume sending.

[Native closure](native-closure.md) supersedes this initial worker status.
It covers private enrollment, readback, activation, interruption handling
and recovery with a real Rust worker and synthetic authorities. The
device-only Keychain and Apple signing gates remain open.

## Host boundary

The existing [Rust device](../../crates/formola-sync/src/device.rs) creates a fresh key for each durable update. Its anchor contains that key, a nonce, the ciphertext digest and the version. [ChannelProtector](../../crates/formola-sync/src/custody.rs) implements the same protector interface over an unnamed Unix socketpair. All state interpretation, encryption, recovery and membership changes stay in Rust.

The [private slot index](../../apps/mac/Sources/FormolaProcess/CustodyBinding.swift) maps a trusted installation to an opaque random UUID in a device-only Keychain item. The parent takes the private home’s owner, filesystem and directory numbers plus workspace, incarnation, person and device from a verified session. It rejects a missing, symlinked or group-readable home. CryptoKit hashes the versioned tuple for the account name. This limits metadata exposure but cannot hide a known tuple from a party able to inspect the Keychain. The binding and anchor have separate services and remain outside workspaces, synced settings and exports. Restoring into a different directory can require re-pairing. Filesystem identifiers can be reused, so Rust still checks the installation and exact ciphertext.

The [macOS store](../../apps/mac/Sources/FormolaProcess/Keychain.swift) selects its own signed application identifier as the access group. It uses the Data Protection Keychain, requires an unlocked device, requests device-only storage and disables synchronization and interactive prompts. Missing entitlement, unavailable storage and malformed entries fail closed. The volatile test protector is never a fallback.

Apple's [Keychain API definitions](https://github.com/apple-oss-distributions/Security/blob/main/keychain/headers/SecItem.h#L1023-L1037), Git blob `be0a7fa1fe9c23f98707c70ecdc6dfabb5cb3d20` inspected December 19, describe Mac Data Protection support for accessibility and access groups without sync. The [device-only policy](https://github.com/apple-oss-distributions/Security/blob/main/keychain/headers/SecItem.h#L588-L592) excludes migration to a different device. Same-device rollback still needs independent testing.

- The [worker layer](../../apps/mac/Sources/FormolaProcess/SyncWorker.swift) takes the identity a verified session reported. It derives the installation binding, revalidates the installation helper and checks the reserved sibling `Contents/Helpers/formola-sync` against the parent team and the parent bundle identifier with suffix `.sync`. It verifies both the file before spawn and the running process before handling any request. The [worker](../../crates/formola-sync/src/bin/formola-sync/main.rs) receives only the private endpoint on stdin, no arguments, no inherited environment or terminal output. Do not register a listener or multiplex the channel over local/v2.
- In that worker, duplicate the inherited endpoint with `AsFd::as_fd` and `try_clone_to_owned`, convert the owned descriptor to a `UnixStream` and pass `Box::new(ChannelProtector::new(socket)?)` to `Device::resume`. Never use a missing anchor as permission to enroll. Only a fresh, explicitly approved enrollment uses an empty slot.
- The [parent channel](../../apps/mac/Sources/FormolaProcess/Custody.swift) remembers the observed slot revision across reads. An initial add refuses duplicates. Each replacement matches the prior UUID revision and installs a new one in the same Keychain update. Local retirement replaces the secret with a non-secret marker under the same condition. Complete group removal separately.
- An absent binding permits only explicit fresh enrollment after new-kit readback, or a join and its new identity. A malformed binding never authorizes creation. A new slot is a fresh UUID in add-only storage. It receives its first anchor, and only then does the binding name it. A stop in between leaves an unreferenced item, never a workspace that points at nothing. A collision or interrupted setup cannot silently reassign a slot. Retirement keeps the binding pointed at the tombstone.
- Starting over replaces a slot only after a new key was saved. While the worker says it is `ending` the earlier group at its own server, the parent also takes that group's own updates, because its end has to be recorded before a new key exists.
- A binding whose database never enrolled marks a first setup that stopped halfway. Rust accepts that slot again only in an explicit second attempt, only while the anchor is still its first version and only after a new key was saved.
- The account record is one more item per installation, with its own service. A worker reads, replaces or clears it only through frames of its own version. Signing out leaves the item in place, holding nothing.
- [Preview builds](../../apps/mac/Sources/FormolaProcess/DevelopmentCustody.swift) have no signing identity, so macOS gives them no protected items. They keep every entry in one ordinary login-keychain item, and macOS asks before another program may read it. They verify the bundled worker by its recorded digest and the running process by that file's own code hash. Release builds cannot compile this path.
- The private host exercises all of this with synthetic media. Production enrollment stays disabled pending packaging, signing and independent review.

## Failure handling

A version byte (1), operation or response byte and two-byte big-endian body length precede at most 1,024 bytes. Read (1) has no body. Replace (2) requires a prior read and a nonempty body. Replies encode success (0), absence on read only (1), locked (2), retired (3), stale (4) or unavailable (5). Only a successful read returns bytes. Neither slot names nor key material enter command arguments, logs, settings, environment or local/v2.

The worker bounds each transfer to five seconds and closes on any failed exchange. The parent bounds frame I/O once it starts and limits idle time for each [private invocation](native-closure.md). A Keychain operation can itself outlast the deadline. A lost replacement reply means an unknown outcome. Reopen under the writer lease and compare the current anchor with the stored version and ciphertext. On mismatch, stop and re-pair. Rust restores the previous anchor only after a definite SQLite rejection. A crash between stores may cost availability.

## Evidence and remaining gates

Run with the pinned Rust toolchain and Swift 6 available on PATH.

```sh
swift test --package-path apps/mac --filter CustodyTests
FORMOLA_TEST_SWIFT=1 cargo test --locked -p formola-sync --test custody -- --nocapture
```

The [Swift checks](../../apps/mac/Tests/SessionTests/CustodyTests.swift) use an in-memory slot with real socketpair I/O. They exercise replacement, restart, races, lock, revocation, truncated frames and rejection before observing a slot. The [Rust checks](../../crates/formola-sync/tests/custody.rs) cover named sockets, malformed replies, lost acknowledgements and real synthetic enrollment. The [Swift fixture](../../crates/formola-sync/tests/fixtures/CustodyFixture.swift) runs in a separate process with no Keychain access. On Linux set the flag above to include it. On macOS it is included automatically.

On December 19, the original three Swift checks and all five Rust checks passed on Linux x86-64 with Swift 6.2.3 and Rust 1.100.1. The first Rust pass rebuilt core, store, sync and the test directly against precompiled dependencies. The Swift parent launched the Rust test worker through the supplied endpoint. Enrollment, pause, close, reopen and resume succeeded with a rotated key. Replaying the old ciphertext failed. Losing the second acknowledgement left the SQLite state unchanged and the advanced external anchor prevented subsequent resume. No raw or CBOR encoding of either synthetic wrapping key appeared in observed workspace files while open or after close.

The [joined journeys](../../apps/mac/Tests/SessionTests/SyncTests.swift) run two installations through the real worker and a local server. They stop a first setup between slot and database, lose, lock and replay an anchor, retire a slot when its copy leaves the group, and finish interrupted arrivals.

The follow-up at baseline `a69acf976acce3ed734f0f59307eb24c10a34385` passed all six focused Swift checks on Linux. Three new tests used private temporary directories, simulated index rows and a real synthetic child process. They checked identity changes, symlink and permission refusal, missing and raced slots, pre-launch rejection, live process rejection before any anchor read and a successful socket handoff. The tests substituted identity decisions and storage. They did not exercise Apple's signing or Keychain APIs.

The operating system, compiler and allocator can retain copies. Absence of the two synthetic key encodings from observed workspace files cannot establish erasure, backup exclusion or forward secrecy. Signed macOS execution still needs entitlement, lock, reboot, stale-writer, interrupted update, removal, backup and restore trials with independent review. Browser enrollment and production custody remain gated. No real credentials, live enrollments or Apple account were used.
