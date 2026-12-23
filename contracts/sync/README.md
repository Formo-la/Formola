# Verify encrypted records

W8 owns authenticated content. W9 owns the HTTP envelope. In the version 1 synthetic profile [these examples](authenticated.json) freeze the following fixed-width MLS authenticated data. All integer fields are unsigned big-endian. Decode hex fields to raw bytes. The predecessor values are independent framing samples.

| Bytes | Meaning |
| --- | --- |
| 4 | ASCII FSY1 |
| 32 | Opaque group ID equal to the relay handle |
| 4 | Generation, starting at 1 for MLS epoch 0 |
| 1 | 1 for change, 2 for manifest, 3 for Commit |
| 4 | Expected count of earlier frames in this generation. Zero for a manifest |
| 2 + 2 | Part ordinal and count, starting at zero and one respectively |
| 16 | Random frame ID, or transition ID for a Commit |
| 32 | Previous frame SHA-256, starting with the MLS manifest hash. Zero for a manifest |

A change batch is one atomic append. Its encrypted records repeat a logical batch identity and SHA-256 over the ordered event encodings, each preceded by its unsigned four-byte length. Verify the complete batch before changing the base or cursor. A Commit binds the old head. A new authenticated group manifest seals a matching checkpoint identity and one of two decryption identities. Offline recovery uses the separately held identity and independent pinned verification key.

The relay can lie about availability and omit newer records. Trust a single installation writer and an independent freshness witness. Fail closed on divergent prefixes, device identity, sealed records or missing continuity. Code and byte tests are in formola-sync. Recheck both adapters and obtain independent cryptographic, rollback and interoperability review before any live use.

## Encrypted records

These version 1 records support the isolated native integration. Reject an unknown schema, a public handshake, a changed credential or a mismatched external context. The portable local API remains the [domain engine](../../crates/formola-core). Replica-only values never serve as local commands.

| Record | Validation |
| --- | --- |
| Change | One encrypted CBOR map per entity. Its event byte string contains a compact JSON triple of zero-based ordinal, group size and the v2 DomainEvent with exactly that entity in its changes list. Require unique operations across groups, identical command metadata within a group and complete consecutive ordinals. Reassemble before domain replay. |
| Batch | Inside each record repeat a stamp containing the same UUIDv4, inclusive first and last sender sequence, and digest. Sequence one is first. Hash ordered event bytes, prefixing each with its unsigned four-byte big-endian length. An own echo must also match every pending frame byte or the verified cut watermark. |
| Commit | One encrypted MLS handshake in the preceding epoch. Its frame ID is the transition ID. The control plane sees the desired slot, account alias and SHA-256 of each decoded device bearer. The authenticated roster binds these values to MLS fingerprints, persons, devices, permanent writer serials and last accepted stamps. |
| Checkpoint | Ordered manifest, descriptor, at least one archive part and optionally one Welcome. The new owner MLS manifest binds the per-cut age identity to the signed descriptor payload digest. The initial tail predecessor is the digest of the manifest ciphertext. |
| Descriptor | Untagged COSE Sign1 with a protected ESP256 algorithm, no unprotected headers and external authenticated data consisting of the ASCII bytes `Formola checkpoint 1`. The CBOR payload covers format 1, schema 2, scope hash, handle, new generation, verified prior head, prior descriptor digest, cut, owner seconds, recipient version, ordered (ID, size, SHA-256) triples and whole age file SHA-256. Only verify against an independent pin. |
| Receipt | A separate owner COSE signature with context `Formola publication 1` covers scope, generation and descriptor digest, and recovery recipient version. An exported recovery file contains only the descriptor and archive parts. |
| Pairing | TLS records stay opaque to [the service mailbox](../hosted/mailbox.json). Ascending global indices 0 through 23, at most 16 KiB each. Authorize using the SHA-256 of the first 16 bytes of the decoded independent pin as a one-use mailbox reference. Keep the complete pin off the relay. The joining device's first message ends with an HMAC-SHA-256 of that message, prefixed by the ASCII bytes `EXPERIMENTAL-formola-pair-v2 hello`, under the 32-byte pin. The owner answers no message without it. |

Hash exactly the bytes authenticated by the sender. CBOR uses the pinned ciborium serializer with declaration-order fields. The native implementation encodes IDs and digests inside maps as fixed-length arrays of unsigned bytes, and binary payloads as byte strings. The scope hash covers the exact operator origin, group handle, owner MLS fingerprint and independent X9.62 public key. The descriptor does not supply the verification key. A second implementation needs independent byte comparisons, including encrypted-record contexts, before compatibility can be claimed.

The [public ESP256 example](cose.json) was generated independently with Python cryptography and OpenSSL. Its signed bytes follow RFC 9052 section 4.4, with a literal short ASCII payload, protected map `a10128` and P-256 signature in 32-byte R and 32-byte S format. Only public material is retained. The test checks signature validity under the native provider and rejects a changed context or pin. The example checks framing and verification, without certifying the full protocol.

## Accountability and limits

The client probes capabilities without any authorization header before sending bearer, session or ticket values. It requires version 1, the expected authentication mode, matching ceilings and all common operations. The check establishes compatibility only. Outside the loopback address the operator is authenticated by a TLS certificate the computer trusts, and the normalized address stays pinned to the workspace.

In hosted integration, create `DeviceRegistration` before the account reservation or join handshake. Send its public slot and digest. Bind the returned handle and alias exactly once through `prepare_hosted` or `join_hosted`. The directory receives the opaque pairing reference through `Pairing::reference`. Contact with a directory or obtaining an account session cannot install a workspace. [The hosted journeys](../../crates/formola-sync/tests/worker/hosted.rs) run this lifecycle through the real account and relay Workers in a local runtime.

## Packed changes for new groups

The [change fixture](change.json) freezes both encodings of one synthetic issue update, its packed logical digest and the complete packed plaintext. The v1 HTTP envelope, FSY1 authenticated data, MLS suite and generation semantics are unchanged. A frame position counts ciphertexts. Device sequence numbers count entity edits. Neither number is a local history cursor.

A fresh group defaults to the **Packed** profile. Its pairing Offer includes `profile` with the CBOR text value `Packed` in the comparison context. A legacy offer omits that field. Its authenticated checkpoint plaintext is the four-item CBOR array `[2, members, next_writer, domain_json_bytes]`. The packed profile uses `[3, members, next_writer, domain_json_bytes, trash]`. The last item maps active deletion operation UUIDs to the Owner's first verified time in seconds. Check that the person and writer for **each** device match the domain bindings, the designated owner is first and the ledger covers the current deletions. The signed descriptor still covers domain schema 2. Installation and adoption require the known group profile.

For Packed, encode the following definite-length CBOR arrays with shortest unsigned integer lengths. UUIDs in the fixed positions below are 16-byte strings in network order. Use the same lexical UTF-8 field order as the Rust v2 JSON maps. Values and observations retain their domain types, including text UUIDs. No compression is permitted.

1. Each logical event is `[ordinal, group_size, [workspace, device, actor, op], entity, command, change]`. Take the five binary identifiers from a v2 DomainEvent and one entry of its changes array. The command map holds the remaining event fields except changes. The change map holds that one entry except id. The ordinal is zero based. Reassemble all consecutive siblings under identical command metadata, reject duplicate operations and require exact canonical re-encoding before Rust domain replay.
2. One append holds up to 64 logical events. Include whole commands only. Hash the logical event bytes in order, prefixing each with its four-byte unsigned big-endian length, independently of frame boundaries.
3. Each frame plaintext is `[2, batch_uuid, first, last, digest, event_bytes]`. The digest is a 32-byte string. The last item is an array of 1 to 32 CBOR byte strings, one per logical event. Repeat the same batch UUIDv4, sequence range and digest in every frame. The sender reserves framing space and splits below 124 KiB of events per frame. Apply the existing 128 KiB ciphertext and 512 KiB append limits after sealing. Reserve skipped-key capacity for the actual number of MLS messages.
4. Bind every ciphertext to sender, expected predecessor, position, ordinal, frame count and frame ID as in v1. A complete verified append updates the device watermark once. Never infer a missing logical event from fewer frames. An unacknowledged reservation still requires exact byte retry or verified exclusion before resealing.

### Compatibility and recovery

The protected local record holds the legacy map for a legacy group and a versioned pair `[2, record]` for Packed. Old readers cannot reopen the pair, restore the new plaintext checkpoint or understand a Packed change. Profile disagreement also changes pairing comparison words. Stop on mismatch. Do not approve a mismatch or substitute another decoder. Existing groups keep the legacy writer and exact pending bytes across restart. There is no automatic in-place conversion or mixed-profile append. Keep a matching reader for the lifetime of the group. For cutover, first reconcile all devices, preserve a separately verified recovery kit and archive, and establish a fresh group from an explicitly chosen verified copy. A recovery fork omits unsent work and later tail edits. Keep the original until the copy and all intended recipients are verified.

## Team16

Review extension for new self-hosted groups only. Use the v1 envelope and the same MLS, comparison and frame algorithms. The operator adapter advertises `activate-team16` alongside the common operations. Send that operation with the ordinary activation body and single-use operator ticket. Its authorization and first-cut durability rules match `activate`. No optional increase on an existing handle. Neither hosted capability discovery nor the hosted parser admits team activation. None of the ordinary v1 vectors change.

| Record | Ordinary Packed | Team16 |
| --- | --- | --- |
| Authenticated offer profile | `Packed` | `Team16` |
| Protected local record | `[2, record]` | `[3, record]` |
| Checkpoint plaintext | `[3, members, next_writer, domain_json_bytes, trash]` | `[4, members, next_writer, domain_json_bytes, trash]` |
| Active roster and encrypted transition window | 8 each | 16 each |
| Native relay state | format 1, no team marker | format 2 and `team_devices` equal to 16 |

A reader must agree on the negotiated profile, owner, complete roster, device identities and epoch. Refuse an unknown or mismatched profile. Old readers cannot write a team group. Use a capable server for recovery. A format change without its marker is invalid. Do not infer group rights from a capacity advertisement or a device count. Keep the legacy and ordinary Packed encodings pinned.

## When a device asks

[The trigger cases](triggers.json) fix when a device contacts its server, on one rising clock in milliseconds. Each step signals an event, starts or ends a run, or names when the next one is due. [Rust](../../crates/formola-sync/src/schedule.rs) and [the Mac](../../apps/mac/Sources/FormolaModel/SyncSchedule.swift) both run every case. Add a case here before changing the timing in either.

## Private reply

Decision 68 adds a preview alongside the original live invitation. The signed application invokes the private worker on the inherited channel. This is not an extension of the public issue API. Reuse the existing colocated server and identity checks. Never send keys, invitations or pasteboard content to diagnostics, public commands, shell arguments or URLs dispatched by a browser.

- In setup, `requestDevice:{label,replace}` reopens one request for this installation or explicitly replaces it. A hosted destination requires the matching session. No server is required to make an independent request. The reply has `link,label,expires`. The public request carries a label, randomized device and slot, bearer digest, MLS package, public age recipient, hosted flag and expiry. The private channel version 4 has the same operations as 3 but selects a separate, device-only request record. Require read before compare-and-replace. The 1,024-byte limit stands. No new database.
- On the owner, `approve:{request,person,name}` uses the workspace's own service. A null person denotes a deliberate new person. Require a positive `admission` review with workspace ID, title, device label, origin and name. No implicit default. The grant travels through the ordinary cut. Only verified publication promotes the reply into protected owner state. `privateInvitation` and `invitedDevice` in local status permit recopying while current. No copy of a reply is replicated.
- The `formola://request/v1#` and `formola://join/v1#` forms carry unpadded base64url. The former encodes CBOR and the latter an age-encrypted CBOR tuple of request hash, Offer, member alias and display title. Paste the full link into Formola. The display title is a hint. Verify sender independently. Existing `read` resolves the destination locally. `join` requires matching custody, origin and account and an explicit `admission` review without a label before fetching. The trusted app refuses a second local copy. Verify the pinned membership, prior head and authenticated state, bind the claim to this exact invitation during installation and clear the private record after installation. Reconcile interrupted registration before retry.
- The [hosted addition](../hosted/README.md) uses the existing device limits, admission lease and relay protocol. Live participants still compare six words. No older client must parse a new invitation to keep using an existing workspace. Use matching app and worker versions. Browser enrollment, independent assurance and production hosting remain gated.

## Invitation links

Decision 70. Use the private worker with the matching app. Sign-in discovers associations. It does not install a workspace. Never pass a request or encrypted answer through the human interface in ordinary use.

1. The owner calls `offer:{person,name}`. Use the intended existing person ID for another device or null for a new person. Return `status.offer` with `name,person,expires,state,label,link`. The link is available only while waiting. States are `opening`, `waiting`, `review`, `delivery`, `sent` and `expired`. Keep the exact invitation across interruption. Warn before superseding a sent invitation. Sent means accepted by the service. The recipient might still be away.
2. Share `formola://invite/v1#` followed by unpadded base64url of the CBOR array [canonical relay origin, hosted boolean, workspace handle bytes, expiry in Unix seconds, 32 random secret bytes]. One private direct transfer or an optional consented personal keychain handoff. Treat OS sharing surfaces, link handlers, recipient and transport as trusted for this delivery. Never publish, preview remotely, put in arguments, log or forward to web services. Require explicit destination review even on launch from a link. Compare independently if the sender is uncertain.
3. In setup, `read:{invitation}` inspects locally and returns `origin,hosted,handle,expires`. `apply:{invitation,label,replace}` uses the reviewed server and the matching hosted account where relevant. Persist the request atomically before contacting [the service](../hosted/README.md#invitation-delivery). Return those four fields plus `invitation,ready`. Check again with the same link. `pendingInvite` returns that local shape with readiness unchecked or `{}` when absent or unavailable to this account. `cancelInvite` forgets local material only. Require deliberate replacement. Neither action retracts a submitted request. Keep the preexisting installation claim and compare-and-replace discipline. The private request decoder accepts the earlier ten-element tuple as well as the current version. Hold the same 1,024-byte limit and reserve 33 bytes while a claim is absent. The link route, service origin and device name share this budget. Refuse `invitation_size` locally before replacing custody or applying if it cannot fit. A shorter label can help. A 200-byte custom endpoint can exceed the limit even with a one-letter label. Older enrollment options remain compatible there.
4. `refreshOffer` resumes opening, inspects one submission or retries publication delivery. `reviewOffer` checks the same authenticated request, asks for the owner's explicit `admission` review, settles changes and uses the existing account, membership and publication protocol. The cut checks both ticket and complete request digest. `closeOffer` withdraws an unapproved offer. There is no ordinary invitation reply on the pasteboard or in `privateInvitation`. New admissions, restoration and device removal keep the existing identity and key rules.
5. `join` takes the **original** invitation. Fetch and verify the answer, show the workspace, identity and destination, and require affirmative review. Follow the same private installation and continuity checks as above. Until installation completes the pending claim can retry only that answer. Expiry or a subsequent checkpoint may end this opportunity. Neither cancels an already granted slot. Remove it explicitly.

The ticket is SHA-256 of the canonical CBOR bytes. Encrypt the existing request link and age-encrypted private reply separately with AES-256-GCM under the random link secret, fresh random 96-bit nonce per write. Authenticate the ASCII bytes `Formola invitation v1 request` or `Formola invitation v1 grant` followed by the 32 ticket bytes. Encode nonce, ciphertext and tag as one unpadded base64url payload. Only the requesting device has the private age and MLS keys. Maintain SY-08 review and release holds. A holder of the private link may claim first. A device name alone proves no identity.
