# Private native custody and replica lifecycle

Starting point `5000037b096b03ca8a44a9360123a2ec36c1a193`.
The native host in `apps/mac`, the standalone Rust worker in
`crates/formola-sync/src/bin` and this qualification record cover
Final Internal Engineering Closure sections 4.6 and 4.7. Inputs are the enrolled
device and protected slot contracts, the existing CLI registry, native
session identity and synthetic owner fixtures. Required evidence includes
worker/host interoperability, fail-closed transitions and separation of
exercised code from unavailable release prerequisites.

Bible 4.0.0 controls include CORE-01–05, SY-01, SY-04, SY-06–08,
ARC-06, SE-01–09, PRIV-01–05, RS-01–05, QA-01, QA-02, QA-05 and QA-07.

## Native behavior

[Session drafts](../../apps/mac/Sources/FormolaProcess/Draft.swift) retain
the editor generation and Rust's durable intent across helper loss.
`reconcileDraft` asks Rust to acknowledge the exact intent. An absent receipt
leaves it pending. Explicit retry requires the reviewed generation and
operation, then submits only that stored update. A later generation needs new
review. Rejection remains limited to the corresponding unchanged update.
[Installation](../../apps/mac/Sources/FormolaProcess/Installation.swift)
routes the explicit archive copy kind through the large-workspace export and
import commands, retaining fresh identity and path checks.

## Private transport

The [host](../../apps/mac/Sources/FormolaProcess/Replica.swift) takes a fresh
workspace status and writable session, binds the device, and revalidates the
[worker signature](../../apps/mac/Sources/FormolaProcess/Keychain.swift)
before releasing any control frame. The [worker](../../crates/formola-sync/src/bin/formola-sync/main.rs)
accepts one request over an unnamed connected Unix socket on stdin. It
checks directory identity, reads one bounded CLI manifest, checks private
file ownership, resolves the registered store, and checks workspace,
incarnation, person and device in Rust. The host checks the actual uid.
A stale directory, duplicate key, malformed manifest, mismatched metadata
or failed signature must stop the operation. The parent alone selects
the add-only slot index and Keychain item.

The [private socket](../../apps/mac/Sources/FormolaProcess/Custody.swift)
keeps v1 anchor frames unchanged. A v2 control frame starts with bytes
`2, kind` and a two-byte big-endian length. Kinds 0 and 1 carry the
single nonsecret request and terminal result. Kinds 2, 3, 4 and 5 are
single-use exchanges for kit readback, checkpoint review, kit input and
operator ticket. Empty input cancels. Only the selected operation can
ask for its inputs. Requests and exchanges are capped at 8 KiB,
terminal results at 65,535 bytes. The host bounds frame transfer to
five seconds, waits up to three minutes across worker actions and
requires EOF and a clean exit. Worker callback responses have a
60-second read timeout. OS calls and synchronous host callbacks may
outlive these bounds. No listener, argument, log or local/v2 operation
carries these inputs. Only an explicitly selected loopback relay is
available in this worker.

## Recovery and continuity

1. Prepare a new enrollment locally. Save the kit to a separately
   protected offline medium, read it back and confirm. [KitCopy](../../apps/mac/Sources/FormolaProcess/KitCopy.swift)
   accepts a canonical private directory, exclusively creates a
   mode-0600 file, syncs and reopens it with size, type, owner and link
   checks. Keep the medium outside the profile and routine backups.
   File modes alone establish neither encryption nor independent custody.
   Treat uncertain writes as sensitive partial copies. Never overwrite.
2. Rust reopens the exact prepared archive before confirming the first
   protected anchor. The host reserves a new slot only at that first
   write. No missing, locked or tombstoned slot authorizes fallback.
   A crash between index creation, anchor update and database commit
   can cost availability. Stop on discontinuity. Recover separately or
   re-pair, preserving the original local data.
3. Activation is a separate request with an operator ticket. Resume
   through the installed anchor after each worker exit. Reconcile lost
   results against local status and the relay before retrying. Publication
   advances the kit only through the signed receipt. Rotation saves and
   reads back the provisional kit *before* [durable staging](../../crates/formola-sync/src/checkpoint.rs).
   Keep prior and provisional copies until publication and confirmed
   receipt advancement. Local pause, sign-out, remote group retirement
   and local tombstoning have distinct effects.
4. Recovery needs no existing sender, slot or live workspace. Use the
   original operator, an independently retained kit and a separate
   recovery ticket. Verify the signed checkpoint, review generation,
   timestamp, workspace name, handle and gap, and explicitly accept
   possible lost tail data. Only then fork into a private staging
   directory and restore a separate registration. Normal exit and
   refusal remove staging. Forced termination can leave a private
   plaintext staging directory under the installation home. Inspect it
   and the registry before repeating an uncertain recovery. No sender
   credentials are restored.

## Reproduction

Use disposable workspaces and the pinned local toolchains.

```sh
cargo build --locked -p formola-cli
cargo build --locked -p formola-sync -p formola-self-host --bins
TEST_SYNC_WORKER="$PWD/target/debug/formola-sync" \
TEST_SYNC_RELAY="$PWD/target/debug/formola-self-host" \
python3 tests/native.py
```

The [native integration](../../apps/mac/Tests/SessionTests/CustodyTests.swift)
substitutes an in-memory slot and explicit test identity only within the
test target. It uses the actual CLI, worker, disposable loopback server
and independent temporary kit files. Supplying either test executable
requires both. The [session suite](../../apps/mac/Tests/SessionTests/HostTests.swift)
exercises recovery, stale attempts, reviewed copy, Undo, observation
and archive import with disposable registrations.

## Results and limits

On Linux x86-64 with Swift 6.2.3, the final host test build passed
24 of 24 XCTest cases with no skips. The driver used explicit local
binary paths, a separate Swift scratch directory and one build job.
The native worker used the original layout-three store, and the CLI
included the archive transfer change. This is component evidence.
Verify the joined revision against its own CLI, worker and relay.

| Component check | Observed evidence |
| --- | --- |
| Initial controls | A first Swift build exposed a duplicate private type name. Renaming it resolved the collision. A build interrupted by edits was discarded. A standalone lint attempt mixed incompatible dependency feature sets. The worker passed Clippy with the matching compiled dependencies and warnings denied. |
| Launch and interruption | The real worker refused ordinary pipe input and unexpected arguments without diagnostics. The fixture rejected mismatched static and running identities, stale device metadata and unsupported peer acceptance. Killing the actual worker during kit confirmation produced an unknown outcome and zero slot writes. |
| Custody | Empty or damaged readback refused enrollment. A second enrollment, lock, stale anchor and missing anchor failed closed. Read-only status and receipt actions have no slot replacement authority. A cancelled rotation left no staged checkpoint. The wrong kit refused the new publication. |
| Replica and recovery | Separate processes confirmed pause, resume, activation, sync, unlink, relink, rotation, signed receipt advancement, denied recovery and approved fresh-identity recovery. Remote retirement preceded local revocation. Neither registration count nor local slot changed on denied recovery. A separate disposable socket peer reproduced enrollment through recovery using only stdio and loopback. |
| Drafts and copies | A competing exact commit returned the original revision on explicit retry with no additional head movement. Missing and stale receipts preserved pending work. All three copy formats rejected overwrite and reopened under fresh identities. |

The component binaries had the following SHA-256 digests.

| Component | Digest |
| --- | --- |
| CLI | `6830f354e825431a9dcc69027a5b1016083b2cf4673a38a7a52b241e63579d5d` |
| Worker | `77e095bd40263dba2c3ed06a5768e42f49ef22ed91e5b98d4173fe46d1b5b26d` |
| Relay | `b7d27d1de6e3f5a3c4cac882f5ead8c1f36e59c9107ab24546510dfc061e7d22` |

Production enrollment stays disabled. This private worker exercises
the self-hosted owner lifecycle. Peer admission and hosted identity
remain separate [Rust contracts](../../crates/formola-sync/README.md).
A signed macOS target must separately verify bundle and executable
requirements, Keychain accessibility, entitlement isolation, stale
writers, lock, restart, restore, media behavior and actual recovery.
Hardware performance budgets, browser custody, provider authorization,
real credential handling and independent security review remain open.
No measured runtime here qualifies a release budget.
