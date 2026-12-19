# Publish an explicitly chosen copy

`formola-publication` is a synchronous trusted Rust library for [HOST-08 and HOST-09](../../docs/genesis/hosting.md). It uses `formola-store` for enrolled workspace reads, `formola-core` for all issue projections and a separate private SQLite journal for publication management. The optional HTTPS adapter is gated off for live traffic. The client contains no login provider, rendering, background service or automatic issue republishing. The executable [consumer and synthetic service](tests/workflow.rs) use isolated real databases. No account, live origin or user data is required.

## Host contract

1. A trusted native host maps a verified hosted enrollment to `Binding` and `VerifiedSession`. Pin distinct HTTPS relay, management and public origins outside untrusted content. Bind the account, slot, workspace handle, authenticated session deadline, accepted relay policy revision, sync generation and verified synchronized head from W8, W9 and W12. Never accept those facts from a caller, plaintext issue or local export. Symlinked, shared and foreign-owner ledger files are refused on Unix. Other operating systems require a reviewed private storage adapter.
2. Use `Client::open` on a dedicated ledger file in an existing private local directory. Never register that path as a workspace, include it in a portable export or replicate it. The scope binds the host configuration, private workspace, incarnation, person, device and account. A fork or changed identity needs a new ledger.
3. Default publishing is disabled. The owner chooses the workspace policy through the normal revision-checked settings command. `synchronize_policy` sends the current flags and expected prior policy revision under owner authorization. Peers derive a common revision from the observed policy tag digests and values. The verified control receipt must be reflected in a subsequent `VerifiedSession`. A mismatch blocks uploads. Local disable takes effect immediately. Keep reporting remote enforcement as pending until the control receipt arrives. Existing copies remain independently managed.
4. For one issue use `Client::preview` with `IssueCopy`, `Selection` and `Expiry`. Title is mandatory. The other permitted fields are opt-in. Missing due dates are omitted. Plan means direct visible child titles and statuses. For disputed selected fields pass the exact operation tag from the current alternatives via `Selection::choices`. Recheck the result. A separate confirmation is required for every snapshot or update, including delegated text. `SevenDays` is the default. `Preserve` omits the TTL on updates, retaining absolute expiry. `Never` explicitly requests no expiry.
5. Show `Preview::recipient`, `public_origin`, `plaintext`, `disclosure`, the current edition, previous expiry, and the resulting expiry choice. The host must display the same bytes to the person approving them. After an independent decision, call `Client::confirm` with that preview, the reviewed confirmation digest and the matching `Decision`. Dropping the preview cancels before sending. A preview binds the local head, revision, policy, generation, recipient and exact projection. A change requires a fresh preview. During permit acquisition the device compares the checked SQLite generation on the same handle. It separately rechecks the journal, cancellation and deadlines immediately before sending. The digest binds the review and provides no independent authentication.
6. Show a public URL only after confirmed service acceptance. Combine the pinned public origin, `/p/` and `Receipt::link`. The private reference in `CopyRecord` is for updates and withdrawal only. Never expose the management list through an issue, page or log. A local edit or deletion leaves the public page unchanged. A stale update cannot create a new page. Withdrawal is available to the authorized creator even with posts disabled. A reauthenticated creator or owner can use `Removal` with the original private reference and workspace handle through the separate W12 account endpoint. This route accepts no issue content or workspace read operation.

The [generation-bound read view](../../crates/formola-store/src/view.rs) captures the authenticated local header, change cursor and synchronization record version. Its queries read only the indexed projections needed for policy, selected issues, alternatives, plan or counts. An intervening local generation change invalidates the view. The client never needs to open the sealed synchronization record or reconstruct the entire domain. The verified session must still come from the trusted synchronization host. A record version alone cannot authenticate enrollment.

## Transport separation

`Transport` is a host capability. Use strict TLS, pinned origins, no redirects, bounded responses and deadlines, a trustworthy clock in Unix seconds, and a nonblocking cancellation flag. Apply the relay credentials solely to the first two rows. Send one JSON object per POST with `Content-Type: application/json`. Recheck responses and avoid logging raw URLs, headers, op IDs or bodies. The public read origin has no management actions.

| Recipient and path | Outbound data | Purpose |
| --- | --- | --- |
| Hosted relay `/v1/policy` | Opaque handle and slot, new and expected revision, enabled and member flags | Owner-only control |
| Hosted relay `/v1/permit` | Opaque handle, reference, operation, slot, policy, expected edition, action and SHA-256 | Single-use authorization, 30 seconds |
| Isolated manager `/v1/write` | Handle, reference, operation, expected edition, action, projection hash, permit and exact copy | Publish selected plaintext, refresh a badge or withdraw |
| Isolated manager `/v1/status` | Private operation and reference | Reconcile an uncertain response |
| Reauthenticated account `/v1/remove` | Opaque handle and private reference | Emergency removal without workspace access |

Management requests carry no account headers, cookies, workspace credentials or keys. The trusted account adapter supplies session authentication on its own endpoint. The relay and publisher must still enforce current policy, verified membership, quotas and deadlines at acceptance. A send already authorized can finish during revocation. Reconcile it before describing the outcome. No failure rolls back a private edit.

The optional [HTTPS adapter](src/https.rs) provides `HostedHttp` for enrolled publication and `AccountHttp` for removal. Construct `HostedHttp::new` with the verified binding, account session, device bearer and a trusted exchange. Only the two relay paths receive both `x-formola-session` and `Authorization: Bearer …`. The independent removal client receives a fresh account session and has no device credential. Pin its account origin in trusted host configuration. Session and bearer buffers are cleared on adapter drop. Sensitive headers must still stay out of tracing, dumps, metrics and errors.

The built-in `Rustls` exchange denies all requests before opening a socket until provider approval and a reviewed release change. Its agent requires HTTPS, disables redirects and proxies, limits responses to 8 KiB and sets a ten-second deadline. Exchange implementations are privileged because they receive full wire requests. Never accept an implementation from caller input. The [wire tests](tests/https.rs) inject a synthetic exchange to exercise isolation and ambiguous replies without network access.

## Receipts and privacy

The journal commits an opaque operation, bound intent metadata and digest before sending the copy. It records the originator’s management list, edition, confirmed link, expiry, source UUID and revision, badge state and change cursor locally. It stores no issue plaintext, upload permit or credential. Protect these identifiers and counts as private data. After an unknown outcome inspect `unresolved` and `reconcile`. A missing receipt does not establish rejection. Use `resume` only with an exactly matching regenerated preview. Never create a new operation to retry a possibly accepted write.

Map a verified negative response to `Error::Rejected` only if the service definitively refused the send. Transport ambiguity and malformed acceptance use `Unknown`. A lost response can be inspected after restart. Retrying an old confirmed operation returns the historical receipt, which cannot re-enable a withdrawn link. For a definitely missing operation `close_missing` requires a service status check after the full legal issuance and completion window and within the receipt retention period. Later ambiguous outcomes require account or operator reconciliation. Run `prune_local` with verified time to discard ended management entries and confirmed operation metadata after 30 days. Unresolved entries remain protected.

For a badge, explicitly select `Client::badge` and separately approve `Decision::EnableCountRefresh` for automatic updates. `refresh` runs only after a newly verified sync generation with an empty outbox. It reads the exact open count, including plan issues, and sends only the count, observation seconds and monotonic sequence. Unchanged counts are suppressed. Coalesce throttled changes by recounting on the next eligible sync, with a one-hour minimum and 12 accepted values per UTC day. No idle timer is installed. A missing provenance interval, verified cut, delegated change or unbounded history requires fresh human review. Stopping automatic refresh leaves the prior public value visible until withdrawal. README edits and proxy cache removal are separate human decisions.

## Verification and limits

Run `cargo test --locked -p formola-publication` and `cargo clippy --locked -p formola-publication --all-targets -- -D warnings`. The consumer covers stale and refused sends, private list restart, selected concurrent alternatives, oversized plans, expiry, independent badge approval, delayed delivery and removal. The 65,536-byte bound applies to the exact UTF-8 copy before its transport envelope. The [service validator](../../services/publication/src/contract.ts) accepted the exact Unicode full-projection, preserve-expiry update, badge and withdrawal test strings in an isolated Node 24.22.3 and Effect 4.2.1 check. The following SHA-256 values identify those strings in that order.

```text
60a417bd8ce626e5c364eff68771d5165eeb99621cfc4271b54e687944599204
92db3cf071ac442c264bc9981e4fe73348adbc2501bc27ec5917f1e557c16488
e59925dd5efe9d5e15f32165364866c9be46e46939cd6c33a8c35803cee6d38b
44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a
```

Run `cargo test --locked -p formola-publication --features https` for the optional adapter. To run the [Rust consumer](examples/hosted_fixture.rs) against local Workers on Unix, first build the three staging bundles as directed by [the relay fixture](../../services/relay/integration.mjs). From the repository root use the same Cargo target directory for both commands.

```sh
cargo build --locked -p formola-publication --features https --example hosted_fixture
node services/relay/integration.mjs --publication-fixture
```

The [driver](examples/hosted_fixture.mjs) passes synthetic enrollment over private pipes and verifies digests of the exact credential headers before restoring them for in-memory requests. Both ends reject destinations outside the fixture. The scenario covers policy, permits, publication, a lost write response and status lookup, update with unchanged link and expiry, withdrawal, an open-count badge and emergency removal after account verification. Public reads verify selected fields and terminal 404 responses. This checks the request and response contracts without exercising live TLS.

The tests use synthetic account facts and sealed-record stand-ins. The service itself owns public serving, removal fencing, abuse reports, moderation, cleanup, recovery and server-side capacity. The local host must still supply authenticated enrollment and session facts. Live provider retention, moderation coverage, cost and deletion deadlines remain unverified. Public traffic stays disabled pending the [W11 and W13 gates](../../docs/genesis/work.md).
