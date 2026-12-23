# Local authority, agent access and recovery

The reference is Formola `5000037b096b03ca8a44a9360123a2ec36c1a193` with Genesis 3.0.0 and the pinned [Bible 4.0.0](https://github.com/Formo-la/Bible/blob/2f8ce11cd1853f8b848bcc50eb3c79074b17eb61/BIBLE.md). The December 19, 2026 work covers MA-01 through MA-04, EXT-01 through EXT-03, API-02 through API-05, HOST-08 and HOST-09 under ARC-06, SE-08, SE-09, PRIV-01 through PRIV-05 and QA-07. The changed surfaces are the Rust segment and SQLite store, CLI, Powers, publication client and independent probes. The initial pin and negative controls passed before edits.

## Authority at commit

A local issue write already loaded a checked dependency set. A broker, supervised command or verified repository adapter instead loaded the complete state before applying the same issue operation. That made unrelated history part of the latency and memory cost of one delegated comment. The primary correction is to remove this extra read.

- The [store](../../crates/formola-store/src/lib.rs) checks identity, continuity, consistency and current enrollment under the same immediate transaction as the effect. The [segment](../../crates/formola-core/src/read.rs) accepts the mediated source and method combinations. The existing Rust reducer still authorizes fields, origin, revision and intent. GitHub and independently approved human proposals must pass the local grant eligibility check again. Explicit human approval produces a person edit with its own local operation ID.
- A [grant](../../crates/formola-store/src/grants.rs) keeps peer operation and comment UUIDs separate from internal UUIDs. The command, changed rows, grant debit, fingerprint and compact receipt commit together. Replay, controller lookup and the local log compare the compact receipt against the author, source class, target, internal references, revision and changed fields of the stored operation. A missing authority receipt in an eligible store is damage. After enrollment closes eligibility and a checkpoint retires the original receipt, the compact local record can still be inspected.
- An uncertain write fences new effects. A retry requires verified receipt absence on that serialized broker, the same operation and the same intent. A second retry is refused. Stop, expiry, a lost channel or an unverifiable principal closes access. The writer can win the race with Stop. Reconcile that operation through the trusted local log. The [pipe](../../integrations/powers/src/transport.rs) shares one absolute five-second deadline across input, queue, dispatch and every partial output write.
- The [terminal](../../integrations/powers/src/terminal.rs) holds an exclusive listener lease. After process loss only a new consent can reclaim an abandoned socket with matching owner, type, device and inode. An active or unrecognized endpoint fails closed. The lease never stores issue text, grant, secret or capability. A crash before lease identification can leave an unrecognized path requiring local inspection. Explicit field lists must include title and exclude duplicates. A selected description span remains an alternative to title.
- Publication policy checks previously reconstructed a complete workspace and loaded the sealed synchronization record. The [read view](../../crates/formola-store/src/view.rs) retains the local generation, compact header facts, change cursor and sync version. Each dependent page validates that generation inside its read transaction. A changed generation requires fresh checks. No database transaction spans human review or a provider call. Authenticated session and synchronized-head evidence remain separate prerequisites.

The [CLI](../../apps/cli/README.md) reports an offline build inventory before any workspace exists. The unextended build reports disabled capabilities. An opt-in Linux controller still requires the actual supervised hello. Remote access is disabled in both. Explicit archive commands use the streaming store APIs. Standard portable limits and local v2 are unchanged. Interrupted export jobs discard unconfirmed pages. Archive import creates a separate identity and a malformed archive cannot become a registered workspace.

## Independent trials

The [controller](../../contracts/extensions/probes/controller.py) used a private temporary profile, synthetic data and independent PTY and stdio processes. It killed a listener, verified no remaining grant, bound a fresh supervisor, checked hello and reply schemas, retried one review, observed one effect, stopped the channel and read the local receipt from another process. A separate MCP session denied one read, approved one read, withheld the description, proposed an edit, confirmed it through the controller and refused the stale snapshot. The plugin approval and separate Git checkout also passed. The initial Python MCP 1.29.0 discovery check was followed by isolated checks with pinned Python 1.26.0 and Node client 2.4.0. Both passed. The deliberately incorrect Python consumer exited 42. The Python SDK also exercised an approved real SQLite writer.

The five-package suite with Powers enabled passed 108 tests. Its one opt-in SDK test passed separately. The [store tests](../../crates/formola-store/src/grants.rs) compare encoded rows and receipts against the complete reducer after review and progress. With 64 unrelated issues, each scoped effect read fewer than 16 authoritative records. A deliberately inconsistent receipt was rejected. Enrollment between review and dispatch denied delegated and independently approved writes. A second writer invalidated a captured projection. Synthetic provider tests exercised 20 GitHub cases and 15 publication workflows, including changed audiences, pending effects, stale consent, revocation, missing provenance and lost replies.

The default CLI passed the separate inventory and archive tests with Powers absent. All-target Clippy with warnings denied passed for the five packages with the CLI Powers feature enabled. A follow-up added [supervised OAuth](../../integrations/github/src/device.rs) around the fixed-origin provider interface. Stop is rechecked after the protected store returns. A credential installed during cancellation or expiry is revoked locally. A response combining a pending error with any token closes the flow. Both parsed token strings are taken into clearing buffers before validation. The HTTPS transport also clears its bounded response buffer on drop. The expanded synthetic adapter suite passed 22 cases, including Stop during vault replacement and a mixed token and pending-error reply. These controls do not prove memory erasure inside third-party parsers or revocation at the provider.

### Machine review cost

The [cost probe](../../contracts/extensions/probes/grant_cost.py) ran on a shared Linux host with Rust 1.100.1, one build job and debug builds without symbols. The release fixture generator populated a temporary layout 3 store on tmpfs with seed 41, 10,000 issues and 30,000 operations. Fixture SHA-256 was `6d7987f17f011b28fa6ff7e06b9511c0dc1f75fca4f9a477cd4abf41413cd7fe`. Each timed request used a new foreground supervisor, client, grant and target. Timing started after hello and included the complete review exchange. Each confirmed result was checked by peer receipt and a separate trusted process. The baseline ran last on another unchanged issue in the same store.

| Trial | Review round trips in ms | Supervisor VmHWM in KiB |
| --- | --- | --- |
| Scoped path, before independent mapping checks | 171.479, 74.160, 93.539, 84.307 | 8644, 8628, 8608, 8512 |
| Scoped path, paired run | 69.935, 20.298, 54.439, 35.830, 42.387, 30.038 | 8912, 8916, 8844, 8916, 8712, 8712 |
| Published baseline, paired run | No complete frame by 15,026.576 | 53756 at cutoff |

The paired candidate median was 39.109 ms. A separate 100-issue control confirmed both replies. The scoped build took 63.183 ms and reached 8824 KiB. The baseline took 1211.127 ms and reached 11524 KiB. The baseline also exceeded the 15-second drain interval in a separate disk-backed trial. Missing replies are unknown outcomes. The 15-second observation interval does not extend the five-second service budget. These small samples compare the engineering route only. They cannot establish a release percentile, total process-tree memory, durability on physical media or a guarantee for other hardware. Client and generator identities for the paired comparison follow.

| Artifact | SHA-256 |
| --- | --- |
| Published baseline build | `863a1a144e96969b7015684e2e8325770095aa73ea30c82bce2c7852575333df` |
| Scoped development build before the later publication view change | `6830f354e825431a9dcc69027a5b1016083b2cf4673a38a7a52b241e63579d5d` |
| Release fixture generator | `e6e69d995c9deb82233fa55a98c4b2879e82c59dede7d85f93317b3d6b241ba0` |

## Reproduce

Use the [Powers checks](../../integrations/powers/CHECKS.md) for the independent SDK and negative client. Set `baseline` to a separately built Powers CLI from the reference and `generator` to its release `store_perf` example. Both executables must support the disposable store layout. Default Cargo output paths are shown.

```sh
python3 tools/check.py
cargo test --locked -p formola-cli --test access --test archive
cargo test --locked -p formola-store -p formola-github -p formola-publication -p formola-powers -p formola-cli --features formola-cli/powers
cargo build --locked -p formola-cli --features powers
python3 contracts/machine/v1/check.py
python3 contracts/extensions/probes/controller.py target/debug/formola
TMPDIR=/dev/shm python3 contracts/extensions/probes/grant_cost.py target/debug/formola "$generator" M 6 "$baseline"
```

## Remaining gates

No public endpoint, real provider credential, model session or deployment was used. A local grant cannot sandbox code with the user's operating-system authority.

| Restricted capability | Evidence still required |
| --- | --- |
| Distribution of delegated access | Independent gate M review of the local supervisor, installed executable, OS identity checks, physical suspension and revocation behavior. Repeat the scoped review and lost-reply trials on each target. |
| Managed-network access and enrolled grants | A verified device credential store, independent endpoint and network isolation review, a current authenticated Owner cut and operational certificate revocation. Keep the CLI offline. Repeat the [channel trials](../../integrations/powers/CHECKS.md) under authorized deployment conditions before opening a managed interface. |
| Repository and publication effects | Verified [installation, vault and issuer](../../integrations/github/README.md), authorized provider accounts and separately approved [hosting](../../integrations/publication/README.md). Exercise real consent, rotation, revocation, lost-response readback and withdrawal against controlled accounts before enabling either route. |
| Named OpenCode compatibility | The [cold discovery failure](machines.md) also occurred with an independent control before transport launch. Repeat the pinned isolated control and bridge after the upstream client corrects discovery. Require a verified, dedicated approved session before claiming support. No generic contract was relaxed. |
