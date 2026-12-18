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

The local proof excludes enrollment. The relay can lie about availability and omit newer records. Trust a single installation writer and an independent freshness witness. Fail closed on divergent prefixes, device identity, sealed records or missing continuity. Code and byte tests are in formola-sync. Recheck both adapters and obtain independent cryptographic, rollback and interoperability review before any live use.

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
| Pairing | TLS records stay opaque to [the service mailbox](../hosted/mailbox.json). Ascending global indices 0 through 23, at most 16 KiB each. Authorize using the SHA-256 of the first 16 bytes of the decoded independent pin as a one-use mailbox reference. Keep the complete pin off the relay. |

Hash exactly the bytes authenticated by the sender. CBOR uses the pinned ciborium serializer with declaration-order fields. The native implementation encodes IDs and digests inside maps as fixed-length arrays of unsigned bytes, and binary payloads as byte strings. The scope hash covers the exact operator origin, group handle, owner MLS fingerprint and independent X9.62 public key. The descriptor does not supply the verification key. A second implementation needs independent byte comparisons, including encrypted-record contexts, before compatibility can be claimed.

The [public ESP256 example](cose.json) was generated independently with Python cryptography and OpenSSL. Its signed bytes follow RFC 9052 section 4.4, with a literal short ASCII payload, protected map `a10128` and P-256 signature in 32-byte R and 32-byte S format. Only public material is retained. The test checks signature validity under the native provider and rejects a changed context or pin. The example checks framing and verification, without certifying the full protocol.

## Accountability and limits

The loopback adapter probes capabilities without any authorization header before sending bearer, session or ticket values. It requires version 1, the expected authentication mode, matching ceilings and all common operations. The check establishes compatibility only. A trusted, authenticated operator channel remains necessary outside the local harness.

In hosted integration, create `DeviceRegistration` before the account reservation or join handshake. Send its public slot and digest. Bind the returned handle and alias exactly once through `prepare_hosted` or `join_hosted`. The directory receives the opaque pairing reference through `Pairing::reference`. Contact with a directory or obtaining an account session cannot install a workspace. The current hosted account and mailbox lifecycle still needs cross-runtime verification.
