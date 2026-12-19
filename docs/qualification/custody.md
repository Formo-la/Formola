# Bind encrypted sync state to the installation

W8 · SY-04, SY-06 to SY-08, PRIV-01 to PRIV-05, QA-07 · **Partial**. Baseline `22c7b4dca5f06ec33927ee6e51dad22b2f7350b9`. The [replica contract](../genesis/replication.md) requires an independent source of continuity. A matching database and ciphertext alone must never suffice to resume sending.

## Host boundary

The existing [Rust device](../../crates/formola-sync/src/device.rs) creates a fresh key for each durable update. Its anchor contains that key, a nonce, the ciphertext digest and the version. [ChannelProtector](../../crates/formola-sync/src/custody.rs) implements the same protector interface over an unnamed Unix socketpair. All state interpretation, encryption, recovery and membership changes stay in Rust.

The signed parent chooses a fresh random slot per installation and device and keeps the mapping outside workspaces, synced settings and exports. The [macOS store](../../apps/mac/Sources/FormolaProcess/Keychain.swift) selects its own signed application identifier as the access group. It uses the Data Protection Keychain, requires an unlocked device, requests device-only storage and disables synchronization and interactive prompts. Missing entitlement, unavailable storage and malformed entries fail closed. The volatile test protector is never a fallback.

Apple's [Keychain API definitions](https://github.com/apple-oss-distributions/Security/blob/main/keychain/headers/SecItem.h#L1023-L1037), Git blob `be0a7fa1fe9c23f98707c70ecdc6dfabb5cb3d20` inspected December 19, describe Mac Data Protection support for accessibility and access groups without sync. The [device-only policy](https://github.com/apple-oss-distributions/Security/blob/main/keychain/headers/SecItem.h#L588-L592) excludes migration to a different device. Same-device rollback still needs independent testing.

- Within the native module, call `DeviceCustody.serve(slot:launch:)` on a serial background executor. The closure must launch a signature-verified dedicated worker with the supplied endpoint as standard input and return immediately. Keep the other descriptors private. Do not launch user-selected commands, register a listener, or multiplex this over the ordinary helper pipe.
- In that worker, duplicate the inherited endpoint with `AsFd::as_fd` and `try_clone_to_owned`, convert the owned descriptor to a `UnixStream` and pass `Box::new(ChannelProtector::new(socket)?)` to `Device::resume`. Never use a missing anchor as permission to enroll. Only a fresh, explicitly approved enrollment uses an empty slot.
- The [parent channel](../../apps/mac/Sources/FormolaProcess/Custody.swift) remembers the observed slot revision across reads. An initial add refuses duplicates. Each replacement matches the prior UUID revision and installs a new one in the same Keychain update. Local retirement through `DeviceCustody.retire(slot:)` replaces the secret with a non-secret marker under the same condition. Complete group removal separately.
- Keep the launch closure internal. Shipping a dedicated sync worker and binding the slot registry to its verified installation remain integration work. This revision activates no sync command, enrollment, user interface or network service.

## Failure handling

A version byte (1), operation or response byte and two-byte big-endian body length precede at most 1,024 bytes. Read (1) has no body. Replace (2) requires a prior read and a nonempty body. Replies encode success (0), absence on read only (1), locked (2), retired (3), stale (4) or unavailable (5). Only a successful read returns bytes. Neither slot names nor key material enter command arguments, logs, settings, environment or local/v2.

The worker bounds each transfer to five seconds and closes on any failed exchange. The parent waits for the next command while idle and bounds frame I/O once it starts. A Keychain operation can itself outlast the deadline. A lost replacement reply means an unknown outcome. Reopen under the writer lease and compare the current anchor with the stored version and ciphertext. On mismatch, stop and re-pair. Rust restores the previous anchor only after a definite SQLite rejection. A crash between stores may cost availability.

## Evidence and remaining gates

Run with the pinned Rust toolchain and Swift 6 available on PATH.

```sh
swift test --package-path apps/mac --filter CustodyTests
FORMOLA_TEST_SWIFT=1 cargo test --locked -p formola-sync --test custody -- --nocapture
```

The [Swift checks](../../apps/mac/Tests/SessionTests/CustodyTests.swift) use an in-memory slot with real socketpair I/O. They exercise replacement, restart, races, lock, revocation, truncated frames and rejection before observing a slot. The [Rust checks](../../crates/formola-sync/tests/custody.rs) cover named sockets, malformed replies, lost acknowledgements and real synthetic enrollment. The [Swift fixture](../../crates/formola-sync/tests/fixtures/CustodyFixture.swift) runs in a separate process with no Keychain access. On Linux set the flag above to include it. On macOS it is included automatically.

On December 19, all three Swift checks and all five Rust checks passed on Linux x86-64 with Swift 6.2.3 and Rust 1.100.1. The first Rust pass rebuilt core, store, sync and the test directly against precompiled dependencies. The Swift parent launched the Rust test worker through the supplied endpoint. Enrollment, pause, close, reopen and resume succeeded with a rotated key. Replaying the old ciphertext failed. Losing the second acknowledgement left the SQLite state unchanged and the advanced external anchor prevented subsequent resume. No raw or CBOR encoding of either synthetic wrapping key appeared in observed workspace files while open or after close.

The operating system, compiler and allocator can retain copies. Absence of the two synthetic key encodings from observed workspace files cannot establish erasure, backup exclusion or forward secrecy. Signed macOS execution still needs entitlement, lock, reboot, stale-writer, interrupted update, removal, backup and restore trials with independent review. Browser enrollment and production custody remain gated. No real credentials, live enrollments or Apple account were used.
