# Encrypted replicas

This crate is the encrypted side of a shared workspace: the owner's device, its members, the relay client and the client of Formola's account service ([W8 and W12](../../docs/genesis/work.md)). [The private worker](src/bin/formola-sync) runs it for the Mac app, one action per process. [Decisions 53 to 60](../../docs/genesis/decisions.md) hold the choices behind it. Use disposable workspaces and [the self-host relay](../../services/self-host). No release build starts it before the review in [SY-08](../../docs/genesis/replication.md).

A relay is reached over HTTPS and must present a certificate this computer trusts. Plain HTTP works only on the loopback address, for tests and local operators. The address is normalized and pinned per workspace. No redirect and no proxy is followed.

## Run it

From the workspace root, use the pinned Rust toolchain. The first command needs no server. The second and third start real local servers on free ports, use disposable codes and stop them again. The last runs the worker against Formola's own account and relay Workers in a local runtime, with a GitHub that exists only there. [Build the services](../../services/README.md) before it.

```sh
cargo test --locked -p formola-sync --lib
cargo build --locked -p formola-self-host -p formola-sync --bins
FORMOLA_SELF_HOST="$PWD/target/debug/formola-self-host" \
  cargo test --locked -p formola-sync -- --include-ignored --skip hosted::
node services/relay/journeys.mjs \
  cargo test --locked -p formola-sync --test worker -- --ignored hosted::
cargo clippy --locked -p formola-sync --all-targets -- -D warnings
```

[The two-device exchange](src/e2e.rs) uses the public API directly. [The worker's journeys](tests/worker) drive the real process the way the app does, through an own server and [through the hosted service](tests/worker/hosted.rs). Read them alongside [the public API](src/lib.rs), [authenticated framing](../../contracts/sync/README.md) and [the transport examples](../../contracts/hosted/relay.json).

All entry points are synchronous. Give one sync session at a time a worker thread. Ordinary writes still go through the same local engine. The host supplies UNIX seconds, a rising clock in milliseconds for the triggers and a stop flag that is checked between network actions. Do not run a second reducer.

## Host integration

1. **Turn on.** Start with a local `formola_store::Workspace`. Show the server, the recipients and the limits first. `Relay::at` takes the address and `verify` asks the server what it can do before anything else is sent. `Enrollment::prepare_with` creates an offline owner group, seals the first copy and returns a separate `RecoveryKit`. Its `Setup` names this device, asks for the larger group or replaces a group that ended. Save the kit, read it back from the disk and pass those bytes to `confirm`. It opens the exact archive and rejects a workspace that changed meanwhile. Never log the bytes. A sample workspace is refused.
2. **Publish.** Get a one-use code for the opaque handle and call `Device::publish`. It settles an unknown earlier outcome before it uses the code. Save the signed receipt in the kit with `RecoveryKit::advance`. A prepared kit alone proves no upload. Hold the `Protector` outside the workspace. After a restart call `Device::resume`. `MemoryProtector` only lasts for one process.
3. **Start over.** `Setup.previous` accepts a group that was retired or never published. A first setup that stopped after its protected slot was written, and before the database knew, goes on with `confirm_again`. Nothing else may take an occupied slot.
4. **Invite.** `Device::invite` takes a person's UUID for another device of theirs, or none for someone new. `Pairing::invitation` is the text for a paste or a QR code: version, pin, handle, server address and a checksum. `Pairing::code` is the 52 characters someone can type, which name no server. The other side uses `Pairing::join` and `mailbox_join`. `name_device` sets the joining device's name before its first message. Once it arrives, sync and call `Device::refresh`. Both people confirm that exact position, so a later change needs a new invitation.
5. **Compare.** `compare` returns the six words with the workspace, person, device and server they stand for. The interface must ask both people. `confirm` sends each answer over the encrypted channel. An accepted `Admission` allows one change to the group. Membership covers every current record, including unresolved versions and recoverable Trash.
6. **Change the group.** `prepare` one `Change`, then `publish`. It resumes from protected state after a stop. Call `Joiner::install` only after publication. A missed Welcome needs a fresh invitation. If the owner had unsent edits when someone joined, `status` sets `recipient_review_head`. Show them to the owner and call `confirm_recipients` with that generation and head only after a yes. Removing a device can replace the recovery key in the same step. Save the provisional kit first, read it back into `publish` and keep the old one until publication succeeds.
7. **Sync.** Drive `Triggers` from local commits, focus, reconnect and requests. Call `sync` when `begin` says so, then `finish`. [The shared cases](../../contracts/sync/triggers.json) fix the timing for every host. Commits wait two seconds after the last edit and ten at most. A quiet workspace has no timer. One run starts at most sixteen requests in thirty seconds.
8. **Read the outcome.** `Current` means this device applied everything up to the last observed head and had nothing left to send at that moment. Any local edit ends it. `More` keeps the progress. `Checkpoint` means the owner replaced copies this device never saw: show it, then call `adopt`. Later edits survive and are sent in order. A conflict stays open for a person.
9. **Pause, leave, end.** `pause` is stored. One run can still be approved. `sign_out` and `relink` disconnect and reconnect one workspace. The slot on the relay stays. Only the owner can `retire` a group. After that, or after a removal, [the store](../formola-store/src/removal.rs) can keep the copy as a workspace of its own.

## Account and recovery

`accounts::Service` reaches the hosted service over HTTPS. Tests put a serialized [`Boundary`](src/accounts/tests.rs) in its place. Never forward one of its requests, follow a redirect, log a body or copy a header. The only provider address accepted is GitHub's fixed device page, returned as data. This library never calls the provider.

1. **Sign in.** `DeviceFlow::start` returns the code and the page. Poll no sooner than `next_poll`. Show the account that GitHub confirmed and call `confirm` only after a yes. With eight sessions in use it returns them, so a person can choose which one ends. `Grant` is what a host stores in protected storage. `Hosted::resume` accepts it only for the two addresses it was issued for.
2. **Turn on.** `Hosted::reserve` checks that the workspace fits before the service sets a place aside. Retry an uncertain reservation on the same object. Confirm the saved kit, then `initialize`, `activate` and `publish`.
3. **Invite.** `Hosted::pair` opens the mailbox on either side. The owner names the account that may answer. The recipient's code is read out by them and never looked up.
4. **Look after it.** `discover` lists handles, slots and open invitations. It names no workspace, because the service doesn't know one. `sessions`, `revoke`, `sign_out` and `close` act on the account alone. `close` changes nothing while something is in the way and says what.
5. **Recover.** The kit names its server. On an own server the operator confirms the generation and issues a short-lived read code for `RecoveryKit::retrieve_view`. On the hosted service the owner signs in again within five minutes and uses `recovery_info` and `retrieve`. Restart if the generation changes. Show the name, generation, time and gap, and ask before `Recovery::fork` writes a new workspace. It carries no sender authority. Later edits can be missing, and an old copy above the known floor can't be told from the newest one.

After [building all three services](../../services/README.md), the [joined fixture](examples/account_fixture.rs) checks the account client against the real Workers through private pipes. Do not record what passes through them.

```sh
cargo build --locked -p formola-sync --example account_fixture
node services/relay/integration.mjs --account-fixture "${CARGO_TARGET_DIR:-target}/debug/examples/account_fixture" --account-pairing
```

## Local observations

See [checkpoint and recovery measurements](../../docs/qualification/runs/simplify-replica.md) for paired trials, the interrupted transfer, the quota correction and remaining limits.

The [qualification run](../../docs/qualification/sync.md) with the opt-in local server passed all 27 native debug tests, including the serialized account consumer, real two-device exchange and interrupted-transition restart cases. It used the frozen service bytes and emitted no test traffic outside loopback. This count excludes provider fixtures. The separate [age probe](examples/age_vectors.rs) used the uncompressed binary hybrid fixtures in the locked age 0.13.0 package. Three decrypted payloads matched their expected hashes and fourteen malformed or nonmatching inputs failed. The test compares acceptance and payloads only. It does not check each error category or demonstrate interoperability with a running second client.

```sh
cargo run --locked -p formola-sync --example age_vectors -- \
  "${CARGO_HOME:-$HOME/.cargo}"/registry/src/index*/age-0.13.0/tests/testdata/testkit
```

## Failure policy

| Result | Host action |
| --- | --- |
| `Waiting`, `Paused`, `Cancelled` | Continue the current consent flow when its next flight is available, or leave work pending. Never infer rollback. |
| `Throttled(seconds)`, `Limit` | Honor a positive delay through `Triggers::defer_until`. Zero denotes a missing delay. Require a fresh host trigger. Stop at capacity. Preserve the outbox. |
| `Large` | One encrypted copy can't hold this workspace. Room on a server doesn't help. Say so and keep working locally. |
| `Offline`, `Unknown`, `Conflict` | Reconcile the durable record with the current head. Do not issue a different Commit for an unknown transition. |
| `Review`, `Expired`, `Revoked` | Inspect local work and identity. `Revoked` from a relay means this device or invitation has no place there. It is insufficient evidence that another copy was erased. |
| `Authentication` from a service | The account session ended, or another account is signed in. Sign in with the account this workspace uses. Nothing was removed. |
| `Untrusted` | The server's certificate isn't trusted here. Send nothing and say so. |
| `Authentication`, `Invalid`, `Incompatible`, `Continuity` in a stream | Block the affected stream. Compare a trusted copy, update a compatible reader or pair afresh. Never skip a bad frame. |
| `Storage`, `Crypto`, `Domain(code)` | Preserve the original. Inspect the typed cause without logging content. A confirmed local save remains a separate fact. |

## Encryption and authority

- The [provider configuration](src/mls.rs) uses mls-rs 0.58.1 with std and private_message and the AWS-LC provider. Group suite 2 is fixed. The resolved graph must exclude prior_epoch and out_of_order. Basic credentials are fingerprints of signature keys. Only owner-authenticated pairing and the sealed roster provide person and slot bindings. The group ID equals the opaque relay handle. Generation one is MLS epoch zero. Handshakes use encrypted Commits, required update paths and embedded trees in Welcome.
- [Pairing](src/pairing.rs) uses TLS 1.3 and the pinned SHA-256 of an ephemeral raw public key in DER SubjectPublicKeyInfo format. The verifier delegates TLS signature verification to rustls. No early data, resumptions or tickets. The mailbox identifier is the hash of the first 16 bytes of the independently shared pin. The comparison context binds both offers, roles, head, credential digests, full pin and MLS KeyPackage reference. The exporter label is `EXPERIMENTAL-formola-pair-v2`. Read the first 66 bits most significant first as six 11-bit indices in the English BIP-39 word list. The MLS provider checks the package during the Commit. The earlier comparison alone grants nothing.
- The [stream](src/stream.rs) sends a complete batch or leaves its logical operations pending. New groups use [Packed changes](../../contracts/sync/README.md), with at most 32 events in each encrypted frame. Established groups stay on the original codec, including exact retries. A grouped command has one encrypted event per changed entity. Reassemble its ordinals before calling the single domain reducer. Acknowledging an exact own echo does not require decrypting one's spent key. Verify every frame against a transient snapshot before committing the cursor, high-water mark, domain updates and outbox receipt together. A proven competing predecessor burns the reservation and keeps the logical identity. The device stops after exceeding the per-epoch skip budget. Ordered delivery avoids keeping skipped receive keys.
- The [owner protocol](src/checkpoint.rs) persists the pending handshake, exact Commit, withheld Welcome and credential changes before transition. Persist the accepted epoch before sealing the archive. Persist the exact sealed parts before uploading. Publication is a separate acknowledged step. Old Commit records are ciphertext. No history of eight secret epochs is used. A stale device can follow up to eight authenticated transitions. Older devices need fresh pairing.
- [Recovery](src/recovery.rs) uses a single binary age file with two native hybrid recipients. Only an MLS owner manifest carries the per-cut private file recipient. A separate offline recipient and a pinned COSE ESP256 verification key allow recovery without exporting live sender credentials. A signature on the descriptor binds the scope, version, prior head, cut, generation, ordered ciphertext part metadata and full digest. A distinct signed publication receipt maintains the external floor. The relay can omit or replay still-valid material above that floor. Inspection reports the generation, owner-supplied time and gap. Only an explicit `Recovery::fork` imports verified portable content. It resets identity and authority. Later acknowledged tail changes and local edits can be missing.
- The [installation anchor](src/device.rs) uses a fresh AES-256-GCM key per record. Its expected version, ciphertext hash, nonce and key belong in an independent protected slot. The next anchor is written before SQLite. On a definite transaction rejection the old anchor can be restored. An ambiguous outcome must match the durable new anchor or stop. A crash between those writes may require fresh pairing. The old database, WAL or copied file does not carry the corresponding anchor. The local issue database itself contains plaintext.
- Layout four stores [accepted rows](src/device/accepted/pages.rs) in authenticated copy-on-write pages. The sealed record protects both roots. Each changed node gets a fresh key and nonce. Missing referenced pages block dependent reads. Resume and status authenticate the control. Call `Device::verify_accepted` for both complete trees and domain validation. See [format, migration and evidence](../../docs/qualification/encrypted-closure.md).

## Explicit release boundary

Only disposable native local integration is authorized. The app's development builds offer this crate as a preview for test workspaces. Production protection of the keys on signed hardware, rollback resistance across a full restore, crash and erasure audits, an independent implementation, human comparison and accessibility, provider registration, browser trust, real quota and performance evidence and independent sign-off under [SY-08](../../docs/genesis/replication.md) remain necessary. The native proof buffers a bounded checkpoint in memory. Only active checkpoint uploads and downloads can retry one page after an explicit v1 throttle of 1–60 seconds. Allow at most two waits per transfer. Add 1–256 ms of jitter after the full delay and abandon the retry if a second has elapsed beyond that delay. Missing, longer or repeated delays return to the host. An ambiguous reply returns `Unknown`. The library checks cancellation before page dispatch, during waits, after the last download and before installing a joined device. It cannot interrupt a request, decryption or hydration already in progress, or undo a completed write. The native helper supplies no cancellation flag and requires consent before a recovery fork. Interrupted downloads restart at the pinned generation. No guarantee is made about memory scrubbing in libraries, backups, operating-system paging or crash reports.

The operator sees addressing, opaque handles, slots, role changes, network identifiers, bearer proofs, times, lengths, digests, mailbox and membership traffic, epoch transitions, access failures and publication metadata. The pairing and recovery operator is not a trusted authority on current content. An endpoint, recovery-key holder with an archive or authorized participant can disclose plaintext. Removed participants may retain older content and keys. No metadata privacy, remote erasure, universal freshness, availability or compromise recovery guarantee follows from using standard libraries.

## Continuity drill

Use disposable records and the loopback harness. `Enrollment::prepare` remains the eight-device default. Only an explicit `Setup.team` on a capable independent server selects [Team16](../../contracts/sync/README.md#team16). Local status reports the actual device limit, active bindings, locally published generation, any pending cut, known tail frame count outside a cut and the number of pending local operations. A frame can contain multiple edits. These are observations on this installation only.

1. Protect an independent kit. As owner, read it back and record its floor. Run `Device::check_kit` with the imported in-memory copy. The private worker's `checkKit` uses the existing protected read callback and returns `verifiedKitFloor`. It never writes a replacement. Compare with `publishedGeneration`. To retain the new floor separately use `updateKit` with independent verified readback. A rotated key requires the matching replacement.
2. Review `tailFrames`, `pending` and `checkpointPending`. Before planned transfer reconcile unsent work on each device. The owner publishes a cut and verifies an independently saved current kit. Check again for racing writes. When paused, explicitly approve `Triggers::sync_once`, respect its due time, dispatch one `Device::sync` with `once=true`, then finish. Normal triggers cannot authorize an override. Pause remains in force.
3. On a separate clean installation use an authorized recovery ticket and the verified generation. Review the actual archive timestamp, gap and excluded tail. Fork to a new workspace and verify representative issues, counts and comments before accepting the new copy. An encrypted copy holds current records and no former history. Keep the old workspace and any unsent edits intact. Never copy the active anchor, index, session or owner credential between people.
4. A fork starts a new authority. It cannot retire or take control of the old endpoint. Require explicit new pairing, review of the old operator's retention policy and independent resolution of outstanding work. Without a trusted recipient and an authorized archive source, report the gap. Automatic succession is outside this version.

Exercise the boundary with the second command under [Run it](#run-it). Adjust the executable path for a custom Cargo target. The 16-device test may span multiple real rate windows. It waits for explicit minute backoff and never resets the relay clock.
