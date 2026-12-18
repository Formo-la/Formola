# Remote API version 1

These public test values are intentionally synthetic. [relay.json](relay.json) pins the shared transport vectors and [mailbox.json](mailbox.json) pins account-free rendezvous. Use [the service checks](../../services/README.md) and [the authenticated payload definitions](../sync/README.md) with these vectors. The tiny fixture bodies test opaque transport. Applications send only validated protocol ciphertext. The relay cannot determine whether arbitrary bytes are encrypted.

All integers are exact nonnegative JSON integers. A handle, transport digest, account session, bearer or ticket is 32 bytes in lowercase hex. Slot, alias and cut IDs use 16 bytes in lowercase hex. Hash raw binary data with SHA-256. All timestamps are UTC Unix seconds. Require HTTPS without redirects outside the isolated loopback tests. Reject credentials in URLs, uploads with compression or ambiguous lengths and unknown response versions.

## Opaque exchange

POST `/v1/{operation}` with `Content-Type: application/octet-stream`. Empty request `capabilities` precedes sending any credentials. Other bodies have a four-byte unsigned big-endian JSON byte count, UTF-8 JSON, then ordered frame bytes. Header limit 32 KiB. Page limit 512 KiB. A frame descriptor has `id`, `size` and `digest`. IDs are 16 bytes. Only stage descriptors have `kind`. Send every required field. Omit unused fields, including empty lists and null values. On a self-hosted roster set each alias equal to its device slot. At most 64 frames per request. Supply `Authorization: Bearer` with device secret, plus `X-Formola-Ticket` on activation. Hosted operations add `X-Formola-Session`. Recovery requires a fresh original owner session on the hosted service or an operator-issued recovery ticket on self-host. Use a fresh unregistered slot. The exchange never relies on the lost device credential and charges the owner budget. Ordinary device credentials alone cannot request recovery.

All common requests carry `{v:1,handle,slot,gen}` and exactly the operation fields below. Generation 1 starts at head 0 and previous digest equal to the checkpoint manifest digest. Activation and staging use the new generation. A committed transition is keyed by its old generation.

| Operation | Additional fields | Meaning |
| --- | --- | --- |
| activate | cut | Open initial staged generation with an enrollment ticket |
| head | none | Read current counters and pending cut |
| append | head, prev, frames | Compare starting cursor and digest, atomically append all frames |
| receipt | head, frames | Check exact frame descriptors and submitting device at the starting cursor, no raw bytes |
| read | head | Return one committed batch after that starting cursor or an empty summary at the current head |
| pause | head, prev, cut | Owner fences new appends for up to 120 seconds |
| transition | head, prev, cut, roster, frames | Exactly one Commit with ID equal to cut. Each device has slot, alias and bearer digest. Apply ACL with Commit before staging |
| transitions | none | One historical Commit for the requested generation and eligible continuing device, including old head, prev and cut |
| stage | cut, index, frames | Zero-based part offset. Send manifest, descriptor, one or more archives, then Welcome only for additions |
| publish | cut, total | Atomically expose every part and switch generation |
| checkpoint | index | Read a page of parts, advance index by returned frame count |
| recovery | index | Read only sealed descriptor and archives. Restart from zero if generation changed |
| cleanup | none | Delete up to 128 obsolete records |
| retire | none | Set the owner retirement fence for the current generation or the accepted pending generation |

A successful binary reply uses the same prefix. `{v,gen,head,prev,frames}` gives the accepted end cursor, inclusive final digest and frame descriptors. Read operations append raw frames. Checkpoint pages add `index,total`. Summary responses have empty frames and expose `pending,published,cleanup,cutRequested,retired`. Errors are JSON with `v,error`. HTTP 400 denotes invalid or incompatible input, 403 denied, 404 absent, 409 conflict, stale or paused, 413 capacity, 429 throttled and 503 unknown. Delay by `retryAfter` seconds if provided. On unknown outcome inspect status and resend the identical operation only where safe.

Native mailbox routes add a separate packet family. Use `{v:1,handle,slot,index}`. The owner opens `invite` with a separate fresh high-entropy ticket. A prospective peer calls `pair` with that ticket and its own device credential. Then both can `send` or `receive` using only their own credential and one shared increasing index from 0 to 23. Send and receive carry at most 16 KiB raw bytes. Other operations use index zero. `abort` clears the exchange. The mailbox expires after five minutes. No mailbox operation changes membership.

## Hosted controls

Use POST JSON requests with exact `Content-Type: application/json`. These are different service origins. Account flow, relay and publisher never share cookies.

- Accounts `capacity` accepts `{}` before sign-in and returns only `{available}`. Include a valid session to check the account limits too. Availability can change before reservation.
- Accounts `device` and `web` start with `{initiator}`, the digest of a fresh initiating secret. Poll, cancel and confirm send the secret in `X-Formola-Initiator` and the transaction in JSON. Confirm also supplies the expected numeric account string. Web start, poll, cancel and confirm require the exact configured Origin. The callback checks the host cookie and state and exchanges the code with the S256 verifier. A successful identification counts toward five in a rolling hour, including abandoned and signed-out sessions. Only the registered callback accepts a provider GET. After confirmation keep the opaque account session separate from workspace credentials. Reserve with `{slot,op,digest}`, save and verify a recovery kit, then `initialize` with `{handle,confirmed:true}`. Discovery returns only authorized aliases and slots.
- A signed-in device owner can `invite` with `{handle,owner,recipient,ref}`. The intended signed-in recipient can `pair` once with `{ref,slot,digest}`. Send and receive require successful pairing and a live invitation in the same generation. Mailbox `send` takes `{ref,seq,payload}` with a shared sequence from 0 through 23 and 1 to 16,384 opaque bytes encoded as lowercase hex. Allow up to 33,792 JSON request bytes for this route. Acknowledgement returns `{seq}`. Both `receive` and `abort` take `{ref}`. Receive returns `{messages:[{seq,payload},...]}` in sequence order. Allow 800 KiB for the whole response. Abort returns `{ended:true}`. A transition invalidates the invitation. Pair again with fresh credentials after removal. Close a session with `signout` and an empty object. Account `remove` takes `{handle,ref}` for separately reauthenticated removal of an existing public copy.
- Relay `policy` accepts `{handle,slot,revision,expected,enabled,members}` under owner proof. The initial expected revision is null. `permit` accepts `{handle,slot,policy,ref,op,action,edition,projection}`. A publication reference has eight hex digits of creation time followed by 28 random bytes. The operation ID uses eight hex digits of time followed by 12 random bytes. First use must be within five minutes, with at most 30 seconds of positive clock skew. The server clocks retries for 24 hours. The public link is an independent 256-bit random value.
- Publisher `write` accepts the same operation without slot or policy, plus the 30-second permit and `copy`. Do not send account sessions, device secrets or source IDs. `projection` is SHA-256 of the exact UTF-8 copy string. Use compact JSON in [schema declaration order](../../services/publication/src/contract.ts). For create and update, send fields with title and explicit optional selections, then optional ttl of 1, 7, 30 or null. Omission preserves existing expiry or defaults to seven days on creation. Withdraw sends `{}`. Badge sends count, observed and seq. The management origin refuses browser Origin headers. Management `status` uses the private `{op,ref}` pair. Public JSON lives at `/p/{link}`. The public report endpoint accepts a link and one fixed reason. Operator queue and moderation require separate authority.
