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
Since [decision 67](../genesis/decisions.md) `settledDraft` asks Rust to settle
such a save: acknowledged from its receipt, or its text given back when there
is none. A save holds the lock this takes until it is over, so an absent
receipt is final. Nothing is resubmitted by itself. Rejection remains limited
to the corresponding unchanged update.
[Installation](../../apps/mac/Sources/FormolaProcess/Installation.swift)
routes the explicit archive copy kind through the large-workspace export and
import commands, retaining fresh identity and path checks.

## Private transport

The [host](../../apps/mac/Sources/FormolaProcess/SyncWorker.swift) names one
installation, one identity and one action, and revalidates the
[worker signature](../../apps/mac/Sources/FormolaProcess/Keychain.swift)
before releasing any control frame. The [worker](../../crates/formola-sync/src/bin/formola-sync/main.rs)
accepts one request over an unnamed connected Unix socket on stdin. It
checks directory identity, reads one bounded CLI manifest, checks private
file ownership, resolves the registered store, and checks workspace,
incarnation, person and device in Rust. The host checks the actual uid.
A stale directory, duplicate key, malformed manifest, mismatched metadata
or failed signature must stop the operation. The parent alone selects
the slot index and Keychain item. A run that belongs to the installation
rather than to a workspace carries a scope, `setup`, `join`, `recovery` or
`account`, and none of these can name an existing slot.

The [private socket](../../apps/mac/Sources/FormolaProcess/Custody.swift)
keeps v1 anchor frames unchanged. A v2 frame starts with bytes `2, kind`
and a two-byte big-endian length. The worker asks one thing at a time and
waits. An empty answer declines, and declining is always safe.

| Kind | Direction | Meaning |
| ---: | --- | --- |
| 0, 1 | request, response | One action and its terminal result |
| 2 | ask | Save a new recovery key. The answer is what the file really holds. |
| 3 | ask | Confirm six words, recipients, a recovered copy or an account |
| 4 | ask | Read a saved recovery key |
| 5 | ask | A single-use code from whoever runs the server |
| 6 | tell | What is happening. An empty answer stops at the next safe point. |
| 7 | tell | Which workspace is about to fill the vacant slot |
| 8 | ask | Which signed-in place gives way when all are taken |

A v3 frame reads, replaces or clears the installation's account record. It
exists only in a run that was given one. Requests, questions and answers are
capped at 8 KiB, terminal results at 65,535 bytes. The host bounds a started
frame to five seconds, ends a run after 60 seconds of silence and limits the
complete run: five minutes unattended, an hour with a person. The worker
reports at least every second while it works and gives a person up to twenty
minutes to answer. A closed channel stops the worker at its next safe point.
The host then waits ten seconds before it ends the process. No listener,
argument, log or local/v2 operation carries these inputs. An own server is
reached over HTTPS with the system's certificate authorities, or over plain
HTTP on the loopback address for tests.

The host starts sync only from a store this installation registered. A
workspace that comes from elsewhere is written complete to an unused slot
and becomes visible in one step, [`workspace register`](../../apps/cli/README.md).
The host first keeps a private note with its identity, so the next start
finishes an interrupted arrival or retires its unused keys. The same note
covers a copy that leaves its group.

## Recovery and continuity

1. Prepare a new enrollment locally. Save the key outside the profile,
   read it back and confirm. [KitCopy](../../apps/mac/Sources/FormolaProcess/KitCopy.swift)
   creates a new mode-0600 file, syncs and reopens it with size, type, owner
   and link checks. It refuses a folder inside the profile and one that
   others can change. A drive that keeps no permissions is allowed, and the
   person is told. File modes alone establish neither encryption nor
   independent custody. Treat uncertain writes as sensitive partial copies.
   Never overwrite.
2. Rust reopens the exact prepared archive before confirming the first
   protected anchor. The host names a new slot only after it holds that
   anchor. No missing, locked or tombstoned slot authorizes fallback.
   A stop between the anchor and the database leaves a workspace that
   never enrolled, and an explicit second attempt takes its slot over. A
   later stop of this kind can cost availability. Stop on discontinuity.
   Recover separately or keep the copy and pair again.
3. Activation is a separate request with an operator ticket. Resume
   through the installed anchor after each worker exit. Reconcile lost
   results against local status and the relay before retrying. Publication
   advances the kit only through the signed receipt. Rotation saves and
   reads back the provisional kit *before* [durable staging](../../crates/formola-sync/src/checkpoint.rs).
   Keep prior and provisional copies until publication and confirmed
   receipt advancement. Local pause, sign-out, remote group retirement
   and local tombstoning have distinct effects.
4. Recovery needs no existing sender, slot or live workspace. Use the
   original server, an independently retained key and a separate
   recovery ticket or the owner's account. Verify the signed checkpoint,
   review generation, timestamp, workspace name, handle and gap, and
   explicitly accept possible lost tail data. Only then write a new
   workspace to an unused slot. It keeps the person whose key opened it.
   No sender credentials are restored, and refusal leaves nothing.
5. A copy that can't follow its group any more is
   [kept as a workspace of its own](../../crates/formola-store/src/removal.rs),
   with every local change, sent or not. Its keys are retired. The old
   identity can then be invited again.

## Reproduction

Use disposable workspaces and the pinned local toolchains.

```sh
cargo build --locked -p formola-cli
cargo build --locked -p formola-sync -p formola-self-host --bins
TEST_SYNC_WORKER="$PWD/target/debug/formola-sync" \
TEST_SYNC_RELAY="$PWD/target/debug/formola-self-host" \
python3 tests/native.py
```

The [boundary checks](../../apps/mac/Tests/SessionTests/CustodyTests.swift)
and the [joined journeys](../../apps/mac/Tests/SessionTests/SyncTests.swift)
substitute in-memory slots and an explicit test identity only within the
[fixtures](../../apps/mac/Tests/SyncFixtures/Mac.swift). The journeys use the
actual CLI, worker, disposable loopback server and independent temporary key
files, with two installations that pair, edit apart and recover. Supplying
either test executable requires both. The [session suite](../../apps/mac/Tests/SessionTests/HostTests.swift)
exercises recovery, stale attempts, reviewed copy, Undo, observation
and archive import with disposable registrations.

## Results and limits

These results describe the first closure of this boundary, before the
transport above was completed. [The interface record](interface.md) holds the
later evidence. On Linux x86-64 with Swift 6.2.3, that host test build passed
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

Production enrollment stays disabled until the independent review of
[SY-08](../genesis/replication.md). Preview builds offer it for test
workspaces only, with an ordinary login-keychain item in place of the
protected storage they cannot use.
A signed macOS target must separately verify bundle and executable
requirements, Keychain accessibility, entitlement isolation, stale
writers, lock, restart, restore, media behavior and actual recovery.
Hardware performance budgets, browser custody, provider authorization,
real credential handling and independent security review remain open.
No measured runtime here qualifies a release budget.
