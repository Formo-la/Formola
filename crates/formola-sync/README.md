# Encrypted replicas

This crate implements the native, local integration boundary of [W8](../../docs/genesis/work.md). Run it with disposable workspaces and [the self-host relay](../../services/self-host). Transport accepts only the IPv4 loopback address. There is no enrollment route in a production client.

## Run a two-device exchange

From the workspace root, use the pinned Rust toolchain. The last command starts a real local server on an ephemeral port, issues disposable tickets, verifies the exchange and drops the server. The binary path must point to the trusted build. The regular test command omits that process test.

```sh
cargo test --locked -p formola-sync
cargo build --locked -p formola-self-host
FORMOLA_SELF_HOST="$PWD/target/debug/formola-self-host" cargo test --locked -p formola-sync -- --include-ignored
cargo tree --locked -p formola-sync -e features -i mls-rs
cargo clippy --locked -p formola-sync --all-targets -- -D warnings
```

Read [the runnable consumer](src/e2e.rs) alongside [the public API](src/lib.rs), [authenticated framing](../../contracts/sync/README.md) and [the transport examples](../../contracts/hosted/relay.json). All public entry points are synchronous. Run a single owner of the sync session on a worker thread. Ordinary writes still go through the same local engine. Host code supplies timestamps in UNIX seconds, a monotone clock in milliseconds for trigger coalescing and a cancellation flag checked between network actions. Do not run a second reducer.

## Host integration

1. Start with a local `formola_store::Workspace`. Make the choice of operator, recipients, scope, recovery ceiling and disclosure explicit. Use `Relay::loopback(port)` for this proof. `Enrollment::prepare` creates an offline owner group, seals the first cut and returns a separate `RecoveryKit`. Keep the latter on independently protected media. Never log its bytes. Confirm the actual saved bytes with `Enrollment::confirm`. The call reopens the exact archive and checks the original local head. A racing edit invalidates preparation. Sample data is ineligible.
2. Use the opaque handle to obtain a one-use activation ticket. `Device::publish` checks an unknown previous outcome before consuming a ticket. Preserve the kit until the installation itself has been verified. Save the returned signed receipt independently with `RecoveryKit::advance`. A prepared kit alone proves no upload. Hold the `Protector` outside the workspace. On restart call `Device::resume`. The bundled `MemoryProtector` only survives a handover within one process.
3. To invite someone, use `Device::invite` and `Device::mailbox`. Use a deliberate person UUID for another device of the same person, or request a fresh person. Transfer the full 52-character code or the exact same bytes encoded as a QR payload, the opaque handle and expected operator independently. The receiving side uses `Pairing::join` and `mailbox_join`. Only the TLS flights from `exchange` go through the ordered mailbox. Each failed attempt needs fresh keys. Call `Mailbox::abort` on cancellation and discard the pairing object. The service expires unused slots.
4. Use `compare` on the two trusted devices. Independently verify identities, destination and all six words in order. Confirm both sides over the encrypted channel. The fixture transfers the comparison in memory solely to automate the consent boundary. An interface must require the human decision. An accepted `Admission` can authorize one owner change. Membership includes existing private records, conflicts and recoverable Trash.
5. Run `prepare` with the approved change, then `publish`. Processing resumes from protected state after cancellation. Call `Joiner::install` only after publication. A missed Welcome requires fresh enrollment. A member cannot grant another slot. `Device::status` reports the local member bindings, previous publication and exact queued count. The owner can prepare removal with simultaneous recovery recipient rotation. In that case save the provisional replacement kit first, read it back into `publish`, retain the old copy until publication succeeds and advance the new kit using the new receipt.
6. Drive `Triggers` from local commit notifications and explicit lifecycle signals. Call `sync` when `begin` succeeds, then `finish`. A quiet workspace has no timer. Commit bursts wait two seconds after the last local edit with a ten-second ceiling. Start, focus, reconnect and explicit requests run without that delay. A running workspace gets at most one follow-up signal. A normal exchange starts at most sixteen requests and stops starting requests after thirty seconds. A request already in flight can take its remaining transport timeout. Keep foreground checkpoint work separate.
7. `Outcome::Current` means this device applied through the last observed head with an empty local queue at the check. Invalidate it on the next local edit. Conflict review is independent. `More` leaves progress durable. A requested owner cut requires `prepare(Change::Refresh)` and `publish` on an eligible owner trigger. `Checkpoint` requires explicit trust in a skipped owner cut. Call `adopt` after inspection. A surviving local overlay requires separate review of observations and recipients. Oversize overlays and unresolved references stay local for manual reconciliation.
8. `pause` is durable. Use the one-run override only after the requested explicit choice. `sign_out` unlinks local dispatch and clears the supplied relay session. The account host remains responsible for remote session invalidation and cancellation of other runners. `relink` checks the same slot and endpoint. Unlinking does not remove the relay slot or erase local work. The owner alone can retire relay access.

## Account handoff and recovery

The [account adapter](src/accounts.rs) takes an explicit trusted synthetic `Boundary` and a chosen loopback relay port. The [serialized consumer](src/accounts/tests.rs) exercises the flow in memory. There is no default HTTP account implementation. Keep the boundary in one trust domain and never forward a request, follow a redirect, log a body or copy a header. The only provider URL accepted is the fixed GitHub device entry point, returned as data. No provider call runs in this library.

1. After consent, call `DeviceFlow::start`. Respect `next_poll`, retry `Waiting` at the returned time and compare the exact numeric account. Disclose a failed provider revocation. Choose `cancel` or explicitly `confirm` the reviewed identity. An indeterminate confirmation can leave a remote session. Start over with a fresh proof. Keep account credentials separate from device bearers.
2. Call `Hosted::reserve` on an eligible local workspace. Retry an uncertain reservation on the same object and workspace to reuse the exact operation, slot and digest. In-memory attempts do not survive process loss. Let a lost reservation expire before replacing it. Confirm the saved kit with `Enrollment::confirm` before `Hosted::initialize`. The opaque ticket is tied to that initial device. `activate` delegates to the loopback relay. Reconcile a lost activation using `Device::publish` without a new ticket before requesting a replacement.
3. `discover` returns routing hints. `pair` consumes an invitation after checking the independently obtained code against its reference. A lost response needs a fresh invitation. `recovery_info` checks the candidate against the local floor. `sign_out` consumes the account object even when revocation cannot be confirmed. Unlink local device state separately.

Web sign-in, real provider approval, durable session storage, operator credentials, hosted invitation creation and mailbox delivery, account closure and a real hosted activation or recovery run remain outside this adapter. The [joined local fixture](examples/account_fixture.rs) connects the account client to the Miniflare Worker through private child-process pipes. The provider is simulated. The test confirms device login and provider grant disposal, retries the same reservation after discarding its first successful reply, reads back the recovery kit, receives an activation ticket and cancels before relay activation. The authenticated owner cannot recover an unpublished checkpoint before or after ticket issuance. Sign-out completes the flow.

After [building all three local staging bundles](../../services/README.md), run from the repository root. Supply only your trusted fixture executable. The harness passes synthetic credentials through the pipes. Do not record their contents.

```sh
cargo build --locked -p formola-sync --example account_fixture
node services/relay/integration.mjs --account-fixture "${CARGO_TARGET_DIR:-target}/debug/examples/account_fixture"
```

For lost devices, the hosted account adapter can discover a candidate generation through `POST /v1/recovery-info` with the kit handle and a fresh original-owner session. Self-hosted recovery uses an operator-confirmed generation and a separate short-lived read ticket. Check the endpoint and local floor before calling `RecoveryKit::retrieve`. If the generation changes, discard the incomplete response and rediscover. Inspect a complete archive with `RecoveryKit::inspect` and compare its generation against all available independent receipts. The lookup is a hint. A replay above the known floor can still hide a later checkpoint. Explicitly accept the possible loss of later data before choosing `Recovery::fork`. Never use a restored copy as an active sender.

## Local observations

The isolated native debug run with the opt-in local server passed all 19 tests, including the serialized account consumer, real two-device exchange and interrupted-transition restart cases. It used the frozen service bytes and emitted no test traffic outside loopback. This count excludes provider fixtures. The separate [age probe](examples/age_vectors.rs) used the uncompressed binary hybrid fixtures in the locked age 0.13.0 package. Three decrypted payloads matched their expected hashes and fourteen malformed or nonmatching inputs failed. The test compares acceptance and payloads only. It does not check each error category or demonstrate interoperability with a running second client.

```sh
cargo run --locked -p formola-sync --example age_vectors -- \
  "${CARGO_HOME:-$HOME/.cargo}"/registry/src/index*/age-0.13.0/tests/testdata/testkit
```

## Failure policy

| Result | Host action |
| --- | --- |
| `Waiting`, `Paused`, `Cancelled` | Continue the current consent flow when its next flight is available, or leave work pending. Never infer rollback. |
| `Throttled(seconds)`, `Limit` | Honor the delay through `Triggers::defer_until` or stop at capacity. Preserve the outbox. |
| `Offline`, `Unknown`, `Conflict` | Reconcile the durable record with the current head. Do not issue a different Commit for an unknown transition. |
| `Review`, `Expired`, `Revoked` | Inspect local work and identity. A denied request is insufficient evidence that another copy was erased. |
| `Authentication`, `Invalid`, `Incompatible`, `Continuity` | Block the affected stream. Compare a trusted copy, update a compatible reader or pair afresh. Never skip a bad frame. |
| `Storage`, `Crypto`, `Domain(code)` | Preserve the original. Inspect the typed cause without logging content. A confirmed local save remains a separate fact. |

## Encryption and authority

- The [provider configuration](src/mls.rs) uses mls-rs 0.58.1 with std and private_message and the AWS-LC provider. Group suite 2 is fixed. The resolved graph must exclude prior_epoch and out_of_order. Basic credentials are fingerprints of signature keys. Only owner-authenticated pairing and the sealed roster provide person and slot bindings. The group ID equals the opaque relay handle. Generation one is MLS epoch zero. Handshakes use encrypted Commits, required update paths and embedded trees in Welcome.
- [Pairing](src/pairing.rs) uses TLS 1.3 and the pinned SHA-256 of an ephemeral raw public key in DER SubjectPublicKeyInfo format. The verifier delegates TLS signature verification to rustls. No early data, resumptions or tickets. The mailbox identifier is the hash of the first 16 bytes of the independently shared pin. The comparison context binds both offers, roles, head, credential digests, full pin and MLS KeyPackage reference. The exporter label is `EXPERIMENTAL-formola-pair-v2`. Read the first 66 bits most significant first as six 11-bit indices in the English BIP-39 word list. The MLS provider checks the package during the Commit. The earlier comparison alone grants nothing.
- The [stream](src/stream.rs) sends a complete batch or leaves its logical operations pending. A grouped command has one encrypted event per changed entity. Reassemble its ordinals before calling the single domain reducer. Acknowledging an exact own echo does not require decrypting one's spent key. Verify every frame against a transient snapshot before committing the cursor, high-water mark, domain updates and outbox receipt together. A proven competing predecessor burns the reservation and keeps the logical identity. The device stops after exceeding the per-epoch skip budget. Ordered delivery avoids keeping skipped receive keys.
- The [owner protocol](src/checkpoint.rs) persists the pending handshake, exact Commit, withheld Welcome and credential changes before transition. Persist the accepted epoch before sealing the archive. Persist the exact sealed parts before uploading. Publication is a separate acknowledged step. Old Commit records are ciphertext. No history of eight secret epochs is used. A stale device can follow up to eight authenticated transitions. Older devices need fresh pairing.
- [Recovery](src/recovery.rs) uses a single binary age file with two native hybrid recipients. Only an MLS owner manifest carries the per-cut private file recipient. A separate offline recipient and a pinned COSE ESP256 verification key allow recovery without exporting live sender credentials. A signature on the descriptor binds the scope, version, prior head, cut, generation, ordered ciphertext part metadata and full digest. A distinct signed publication receipt maintains the external floor. The relay can omit or replay still-valid material above that floor. Inspection reports the generation, owner-supplied time and gap. Only an explicit `Recovery::fork` imports verified portable content. It resets identity and authority. Later acknowledged tail changes and local edits can be missing.
- The [installation anchor](src/device.rs) uses a fresh AES-256-GCM key per record. Its expected version, ciphertext hash, nonce and key belong in an independent protected slot. The next anchor is written before SQLite. On a definite transaction rejection the old anchor can be restored. An ambiguous outcome must match the durable new anchor or stop. A crash between those writes may require fresh pairing. The old database, WAL or copied file does not carry the corresponding anchor. The local issue database itself contains plaintext.

## Explicit release boundary

Only disposable native local integration is authorized. A production platform protector, rollback resistance across full installation restoration, crash and erasure audits, independent crypto implementation interoperability, human comparison and accessibility, hosted HTTPS and account lifecycle integration, browser trust, real quota and performance evidence, and independent sign-off under [SY-08](../../docs/genesis/replication.md) remain necessary. The native proof buffers a bounded checkpoint in memory. Interrupted downloads restart at the pinned generation. No guarantee is made about memory scrubbing in libraries, backups, operating-system paging or crash reports.

The operator sees addressing, opaque handles, slots, role changes, network identifiers, bearer proofs, times, lengths, digests, mailbox and membership traffic, epoch transitions, access failures and publication metadata. The pairing and recovery operator is not a trusted authority on current content. An endpoint, recovery-key holder with an archive or authorized participant can disclose plaintext. Removed participants may retain older content and keys. No metadata privacy, remote erasure, universal freshness, availability or compromise recovery guarantee follows from using standard libraries.
