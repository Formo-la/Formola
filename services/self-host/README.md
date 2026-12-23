# Run the independent relay

This is an operator-managed, account-free Linux x86_64 reference server for isolated trials. Review [the relay boundary](../../docs/genesis/hosting.md) and [replication](../../docs/genesis/replication.md). Its Rust binary needs a local SQLite database and trusted TLS termination. A self-hosted relay does not contact GitHub, Cloudflare or a publication service. Clients still have to authenticate group history, verify a pairing and keep their own recovery kits. A compromised server can deny service or present incompatible histories.

## Install and test

Build from the reviewed root revision with the pinned Rust toolchain, a C compiler and normal build utilities for bundled SQLite. Vendor or cache the locked dependencies before an offline build. Keep the database directory on a local durable filesystem with working locks, flushes and free-space monitoring. Run the binary as a dedicated unprivileged account with no shell access, a restrictive umask and no outbound network access. Keep the database, WAL, shared memory files, backup and ephemeral operator output accessible to that account only.

```sh
cargo build --locked --release -p formola-self-host
cargo test --locked -p formola-self-host
python3 services/self-host/probe.py target/release/formola-self-host
```

Use the appropriate target directory when overriding Cargo defaults. The probe creates disposable files, a loopback listener and synthetic credentials. To run a private fixture use an empty directory and a fresh workspace handle supplied by the owner. An operator can generate one with a CSPRNG. Check the account and device through an independent authenticated channel. Never pass the issued credential as an argument. Capture stdout directly into a protected delivery path with shell tracing, command logging and terminal capture disabled.

```sh
umask 077
relay=target/release/formola-self-host
db=/var/lib/formola/relay.db
"$relay" ticket "$db" "$handle" > /run/formola/enrollment
"$relay" serve "$db" 127.0.0.1:9090
```

Deliver the secret once and remove the temporary file immediately. It expires in 300 seconds. Activation consumes the ticket atomically with owner registration. If the response is lost, inspect the head with the device credential before retrying. Issuing a fresh ticket invalidates an earlier unused ticket. The operator can run `recovery "$db" "$handle"` only after separately verifying the original owner. This credential authorizes reads of finalized sealed recovery pages for five minutes. It cannot grant current membership, return a device secret or unwrap those pages. The person recovering needs only their saved kit. A kit from an earlier generation starts the read, and the server answers with the current one.

## Invitation links

The [sealed exchange](../README.md#invitation-links) needs neither a hosted account nor a new operator ticket. Allow `POST /v1/enroll` under the same private TLS origin and `application/octet-stream` policy as other relay requests. Its body is a JSON object of at most 32,768 bytes. Preserve the device bearer. Only the current owner device can open, inspect, answer or close a link. Collection uses the same device credential that submitted the request. Keep the device's saved state until access is confirmed.

SQLite holds one bounded enrollment record per workspace. The relay checks expiry on every use. A matching expired read deletes the record. Replacement, explicit closure and retirement also remove the old exchange. Inactive workspaces and backups can retain sealed bytes after the seven-day access limit. Include those in retention and restore procedures. Failed or interrupted requests never justify opening a new link automatically.

## TLS and capacity

Use a private TLS proxy on the same machine. Bind the Rust listener to loopback only. Isolate other local processes, restrict who may reach the listener and prevent proxy bypass. Issue a certificate with the actual endpoint hostname or IP in its subject alternative name. Install the CA through an independently trusted channel. Publish a stable HTTPS origin with no redirects. Mount the upstream at the selected prefix, strip only that prefix and preserve the fixed `/v1/` route and request bodies byte for byte.

Allow POST with exact `application/octet-stream`. Disable caching, transformations, retries, request buffering to disk, body and credential logging and query forwarding. Limit headers, open connections, in-flight bodies and request rate at ingress. Reject unauthenticated bursts before consuming storage capacity. Enforce at most 557,060 request bytes. Set a bounded proxy timeout slightly above the server's ten seconds. Preserve `Authorization` and `X-Formola-Ticket`, strip other incoming credentials and disable browser access. Never forward to an alternate host on failure. Test hostname mismatch, expiry, backpressure, header preservation and denied direct access. For rotation install a replacement cert and key atomically, reload the proxy, check from a provisioned client and revoke any compromised certificate. Do not disable verification during rotation.

The runtime admits at most eight simultaneous requests. An asynchronous queue gives each accepted request access to one open SQLite connection with cached statements. Waiting counts toward the ten-second timeout. A blocking transaction that already started may finish after the caller disconnects. SQLite uses a two-second busy deadline, WAL and FULL synchronous mode. Budget for the live WAL and shared-memory files until checkpoint or shutdown. Never replace or migrate the open database while serving. The kernel limits a page to 512 KiB and 64 frames, a frame to 128 KiB, a checkpoint to 512 frames and 32 MiB, a tail to 16,384 frames and 16 MiB, and an ordinary roster to eight devices. See the [opt-in trial](#optional-new-group-trial). Keep disk headroom for pending and previous generations, metadata, indexes, WAL and backups. The server does not meter the entire disk. Limit the handles issued by the administrator. Alert on disk or quota pressure, close admission first and preserve owner controls. Request interruption leaves an unknown outcome. Check receipts and head, then retry the exact bytes. Never truncate the database to make room.

## Back up, upgrade and retire

- Run `backup "$db" "$fresh_path"` through the binary to use SQLite's online backup API. The destination must be new. Encrypt backups independently and restrict access. The database includes sensitive traffic metadata, bearer digests and temporary pairing records. Keep a separately protected ledger of retirements, removals and highest accepted checkpoints. Record backup dates and retention limits.
- Restore offline into a clean isolated service account. Verify the backup digest, SQLite integrity, schema and expected workspace state with the owners. Reapply every retirement and revocation. Fence pre-loss tickets, recovery reads and pairing state. If continuity cannot be verified, keep the restored endpoint offline. Migrate from a verified device to a fresh handle, group, credentials and invitations. Do not reinstate an older generation as current. A device that read or sent more than the backup holds notices, stops and says so. Its owner can still turn sync off with the restored server and start again there. The local probe demonstrates mechanical backup recovery with no intervening revocations.
- Stop intake, drain writers and back up before changing binaries. Schema version 1 refuses unknown newer databases. Test an upgrade against an isolated copy. Roll back code only when the old version can safely read current state. Do not restore a stale backup as a rollback. Preserve the original group until a verified migration and explicit retirement.
- Publish an abuse and takedown contact and response schedule before accepting users. Close ingress on abuse, maintain minimal restricted action records and verify operator authority before changes. A retired workspace immediately denies normal requests. `purge "$db" "$handle"` deletes records only after owner retirement or an unpublished initial stage at least a day old. The operator schedules this step and verifies absence. Logical deletion does not erase older backups, SQLite free pages, WAL, peer copies or proxy logs. Disclose those retention periods. Unused tickets and expired mailbox rows require operator housekeeping even though they cannot authorize use after expiry.
- Stop issuing tickets before shutdown, communicate the final sync window and assist migration. Keep recovery credentials independent of relay backups. Lost owner approval, dispute and legal review remain operational prerequisites. No backdoor transfers ownership.

## Optional new-group trial

The ordinary operator route and all previously enrolled groups keep eight devices. A [new Team16 group](../../contracts/sync/README.md#team16) uses a distinct activation capability, the same operator ticket and an immutable larger roster and transition window. Never downgrade its database to a reader that only supports format 1. Back up and restore with the matching server. Preserve the encrypted group and kit separately.

The trial stores one length-prefixed descriptor and opaque payload together per checkpoint frame in SQLite. A stage charges one row per frame plus the state write. Format 1 still charges two per frame plus state. The team cleanup path reserves the original worst case and settles only unused deletion writes against SQLite's actual count in the same transaction. Charge the request, full read allowance and state write even for short cleanup. No daily, minute, page or storage ceiling increases. Large cuts and extended enrollment can still require waiting for rollover. Never auto-repeat an unknown mutation.
