# Replication evidence

RP1 through RP7 were retrieved on 2026-12-13. The correction research below is dated 2026-12-18. P records inspection, I marks interpretation, X marks a small check. See the [replication decision](../replication.md) for the proposed product behavior. Research tested neither a network nor a production library.

## Read the protocol first

| ID | Primary source and inspected part | Consequence |
| --- | --- | --- |
| RP1 P | [MLS working group protocol text, 1a441b8](https://raw.githubusercontent.com/mlswg/mls-protocol/1a441b8af19f2dd6dc0b7301a9c788bb8985090f/rfc9420.md), Credentials, Deletion Schedule, Commit, Sequencing of State Changes, Application Messages, Security Considerations and cipher suite registry | Basic credentials assert an identity. Applications must validate bindings. Resolve competing commits, withhold Welcome until acceptance and discard obsolete keys. The delivery service can suppress messages. Suite 1 is mandatory to implement, suite 2 is registered. |
| RP2 P | [MLS architecture working draft, 97414a6](https://raw.githubusercontent.com/mlswg/mls-architecture/97414a6a732b61e3ec18929220364128456ed907/draft-ietf-mls-architecture.md), Key Storage and Retrieval, Recovery After State Loss, Support for Multiple Devices, Application Data Framing, Authentication Service Compromise | Rejoining restores membership. History and application format migration need separate treatment. Authentication service compromise changes the security model. |

The RFC Editor endpoints for RFC 9420 and RFC 9750 returned HTTP 403 through the environment. RP1 is the working group's file named `rfc9420.md`, RP2 is a draft. Check the final texts, errata and any updates before freezing a wire profile. A standards reference does not certify an implementation.

## Select the libraries

Published archives include code, manifest and VCS metadata. Release dates below come from the linked registry entries. Direct dependency counts are nonoptional normal manifest edges, before target filtering or feature expansion. They are a rough review signal. Build time, linked size, memory and battery use remain unmeasured.

| ID | Source, license and maintenance evidence, P | Actual seam and tradeoff, P and I | Decision |
| --- | --- | --- | --- |
| RP3 | [Automerge 0.12.0](https://static.crates.io/crates/automerge/automerge-0.12.0.crate), 37545d0, [index](https://index.crates.io/au/to/automerge) 0.11 in August and 0.12 on Sep 16. [Upstream MIT](https://raw.githubusercontent.com/automerge/automerge/75aac8a069afac57c78cb471ab6c6df0ab5f57aa/LICENSE) from a separate checkout. The release SHA license path returned 404. | Rust 1.90, 16 edges, optional wasm. `src/autocommit.rs` exposes merge, heads, incremental and full saves. `src/read.rs` exposes all conflicting values. `src/sync.rs` assumes reliable ordered peer streams with per-peer state. `tests/test.rs` exercises concurrent map puts and conflict resolution. It could replace the field reducer. Peer protocol, retained change graph, deletion policy, authorization, schema migration, selective history reset, SQL projection and E2EE would still need design. | Reference. Reject as a second authority. Reconsider as the sole document authority if collaborative text becomes essential. Verify the release license then. |
| RP4 | [OpenMLS 0.9.2](https://static.crates.io/crates/openmls/openmls-0.9.2.crate), [MIT](https://raw.githubusercontent.com/openmls/openmls/8a8f83b4b61fc45f28facec25e914992b3465de6/LICENSE), [index](https://index.crates.io/op/en/openmls) Oct 22, newer 0.10 RC in December | Rust 1.91, 9 edges. README distinguishes tested native targets from build-only wasm. `src/group/mls_group/{membership,processing,application}.rs` implement staged commits and private messages. `tests/own_messages.rs` covers sender echo. [RustCrypto 0.6](https://static.crates.io/crates/openmls_rust_crypto/openmls_rust_crypto-0.6.0.crate) pairs crypto with memory storage by default. [SQLite storage 0.3](https://static.crates.io/crates/openmls_sqlite_storage/openmls_sqlite_storage-0.3.0.crate) accepts a borrowed connection, uses bundled rusqlite 0.37 with separate migrations and excludes wasm32. Both MIT manifests. | Strong fallback. Provider surface and row-level persistence complicate sealing and transaction ownership. Reconsider if the smaller group storage boundary in RP5 proves insufficient. |
| RP5 | [mls-rs 0.58.1](https://static.crates.io/crates/mls-rs/mls-rs-0.58.1.crate), [index](https://index.crates.io/ml/s-/mls-rs) Dec 10 following 0.58.0 Nov 18. [MIT](https://raw.githubusercontent.com/awslabs/mls-rs/d7f86c7caf214c4fd2042352ff6d841821f81cee/LICENSE-mit) or [Apache 2.0](https://raw.githubusercontent.com/awslabs/mls-rs/d7f86c7caf214c4fd2042352ff6d841821f81cee/LICENSE-apache) | Rust 1.82, 16 edges. `examples/basic_usage.rs`, `src/client.rs`, `src/group/{mod,mls_rules,snapshot,state_repo}.rs` expose KeyPackage, pending commit, join, encrypted control configuration and explicit group writes. `tests/client_tests.rs` includes removal, self echo and reordering. `src/group/secret_tree.rs` limits forward gaps to 1024 generations. README reports no full third-party security audit. | Integrate provisionally for native, behind an optional adapter. Use the restricted feature trial in SY-06, subject to interoperability and retention review. Test the exact resolution. Reject the sample's unverified identity provider. |
| RP6 | [mls-rs-core 0.27](https://static.crates.io/crates/mls-rs-core/mls-rs-core-0.27.0.crate) and [SQLite provider 0.24](https://static.crates.io/crates/mls-rs-provider-sqlite/mls-rs-provider-sqlite-0.24.0.crate), same upstream and dual license declarations | `src/group/group_state.rs` exposes state bytes, prior epochs and atomic write guidance. Removal cleanup belongs to the app. RP5 `state_repo.rs` writes group state before deleting consumed key packages. Provider `src/group_state.rs` commits its own transaction. Its default bundles SQLCipher and its manifest names rusqlite 0.42. | Integrate core traits. Reject stand-alone provider here. Its native dependency version also differs from [SDB3](platform.md). Buffer mutations under a single writer and persist sealed records with domain changes in one application transaction. |
| RP7 | [AWS-LC provider 0.28.1](https://static.crates.io/crates/mls-rs-crypto-awslc/mls-rs-crypto-awslc-0.28.1.crate), [index](https://index.crates.io/ml/s-/mls-rs-crypto-awslc) Dec 10 at RP5 commit. [WebCrypto provider 0.16](https://static.crates.io/crates/mls-rs-crypto-webcrypto/mls-rs-crypto-webcrypto-0.16.0.crate) with dual license declaration | Both `src/lib.rs` list P256_AES128. Native also lists CURVE25519_AES128. Web provider experimental per RP5, lacks suite 1 in the inspected list. Native default non-FIPS links C code. The sys archive's `builder/main.rs` selects between cc and CMake paths with optional binding generation. [aws-lc-rs 1.19](https://static.crates.io/crates/aws-lc-rs/aws-lc-rs-1.19.0.crate) and [aws-lc-sys 0.47](https://static.crates.io/crates/aws-lc-sys/aws-lc-sys-0.47.0.crate) exact dependencies from provider manifest. | Integrate native provisionally. Defer browser enrollment pending an adequate provider and delivery model. Keep MLS on clients. Service authorization and transport have separate dependencies. |

RP5 storage findings, P. In the same 0.58.1 archive, `Cargo.toml` enables `prior_epoch` and `out_of_order` through `rfc_compliant`. In `src/group/secret_tree.rs`, application and handshake ratchets advance separately. The latter feature saves skipped message keys in an encoded history map. Without that feature the forward loop consumes skipped positions without caching. The 1024 bound limits one forward jump. It does not bound all historical retention. In `src/group/mod.rs`, `insert_past_epoch` copies epoch secrets with the former feature and is a no-op without it. The light repository in `src/group/state_repo_light.rs` sends empty prior-epoch lists to storage.

RP5 transition findings, P. In `src/group/commit.rs`, `CommitOutput` separates the Commit message and Welcome messages from the pending commit. `src/group/snapshot.rs` includes a pending commit snapshot and epoch secrets. `src/group/mod.rs` has separate apply and clear operations. I. The outbound bytes need their own durable record alongside provider state. Reading these paths establishes neither crash safety nor key erasure. A reduced feature graph may change protocol behavior and must pass the profile fixtures before use.

For first-party MIT or Apache 2.0 releases, choose MIT where offered in RP5 through RP7 and include all upstream copyright and permission notices. The two AWS-LC archives have additional terms. Keep the complete top-level LICENSE files, bundled `aws-lc/LICENSE`, third-party fiat license, attribution and disclaimers, preserve non-endorsement, include applicable notices and mark changed Apache files. Reviewed manifests and license texts support permissive redistribution with obligations. Recheck the final locked graph, native binaries and artifacts before shipping. No upstream code is vendored here.

Keep identity validation, trusted state storage and the issue format outside the library. Pin the exact release in the future product lockfile. Exercise paired version upgrades, malformed input and storage restoration against recorded vectors. Keep an old reader for migration. If opaque provider state cannot migrate safely, re-pair with fresh keys and a verified snapshot. Report provider limitations upstream before maintaining a fork. The provider's local secret bytes are never a wire format.

Registry API access returned 403. Used sparse indices, published archives and raw repository files. For archive verification use the [sparse index](https://index.crates.io/ml/s-/mls-rs), replacing the path with the first two characters of the crate name, the next two and the full name for each crate here. Compare the version record's `cksum` to the archive SHA-256. Representative commands run from an isolated directory include the following. Archives in the table matched their sparse index SHA-256 checksums. Test files were read, no upstream suite was run.

```sh
curl -LsS https://static.crates.io/crates/mls-rs/mls-rs-0.58.1.crate -o mls-rs.crate
tar xf mls-rs.crate
head -80 mls-rs-0.58.1/examples/basic_usage.rs
```

## Check concurrent deletion

RX1 X, 2026-12-13. Does preserving competing field values suffice to surface a concurrent deletion? Enumerate all 60 orders of five events that respect one causal edge. Initial title, body and life tags are `i`. Events a and c change title, b changes body, d deletes, and e revises a. Compare changing life only on deletion against touching it on every edit. Reproduce with the following isolated set calculation.

```sh
python3 - <<'PY'
from itertools import permutations
events = {"a": ("T", "x", "1"), "b": ("B", "y", "1"),
          "c": ("T", "z", "1"), "d": ("", "", "0"), "e": ("T", "u", "1")}
def fold(order, witness):
    s = {"T":{"i":"t"}, "B":{"i":"b"}, "L":{"i":"1"}}
    for k in order:
        field, value, live = events[k]
        for f, v in ((field,value),("L",live)):
            if not f or (not witness and field and f=="L"):
                continue
            s[f].pop("a" if k=="e" else "i", None)
            s[f][k] = v
    return tuple((f,tuple(sorted(m.items()))) for f,m in s.items())
orders = [p for p in permutations(events) if p.index("a") < p.index("e")]
for w in (False,True):
    r = {fold(o,w) for o in orders}
    print(w,len(orders),len(r),next(iter(r)))
print(fold("abcdea",True) == fold("abcde",True))
PY
```

Executed as `python3 witness.py` with the displayed Python body. Both produced one final state over 60 schedules. Without life writes the sole life candidate was deleted. With life writes, b, c and e remained live against d. Replaying a after e changed the result even with life writes. That counterexample requires deduplication before reduction. This tiny state space supports the policy choice only. It omits hostile peers, persistence, compaction and transport.

## Reconcile pairing and recovery

Retrieved on 2026-12-18. P records source inspection. Hashes on mutable documents are SHA-256 prefixes of the bytes retrieved. The RFC Editor and age site returned HTTP 403 in this environment. Working group drafts and implementations inform this proposal. Recheck the final RFCs, registries, errata, advisories, label allocation and target support before freezing the wire profile. No upstream test suite, provider build or interoperability run was performed.

| ID | Primary evidence | What it changes |
| --- | --- | --- |
| RP8 P | [C2SP age](https://raw.githubusercontent.com/C2SP/C2SP/main/age.md) `b0a767b91a18`, File key, Recipient stanza, Payload, MLKEM768-X25519. [Rust archive](https://static.crates.io/crates/age/age-0.13.0.crate) 0.13.0, [index](https://index.crates.io/3/a/age) Dec 1, be76859, `src/protocol.rs`, `src/native/pq.rs`, changelog and [repository MIT license](https://raw.githubusercontent.com/str4d/rage/be76859e15521b697a69a22db6dd6253027a9fc0/LICENSE-MIT). | One random file key, multiple independent recipient wraps, authenticated header and stream ending. Finalize output and check the entire stream. `Encryptor::with_recipients` checks compatible labels. The native hybrid identity uses a 32-byte secret. New X25519-only encryption is deprecated by this crate. Its own documentation limits pre-1.0 to testing. Trial the C2SP format with two hybrid recipients. Do not ship the trial crate without production eligibility. |
| RP9 P | [COSE Sign1 structure](https://raw.githubusercontent.com/cose-wg/cose-rfc8152bis/master/draft-ietf-cose-rfc8152bis-struct.xml) `7484e39b0a9a`, [ECDSA signature format](https://raw.githubusercontent.com/cose-wg/cose-rfc8152bis/master/draft-ietf-cose-rfc8152bis-algs.xml) `8713b020c89d`, [fully specified algorithms](https://raw.githubusercontent.com/ietf-wg-jose/draft-ietf-jose-fully-specified-algorithms/main/draft-ietf-jose-fully-specified-algorithms.xml) `b121fc0880e4`. [coset 0.4.2](https://static.crates.io/crates/coset/coset-0.4.2.crate), [index](https://index.crates.io/co/se/coset) Mar 2, dd45835, `src/sign/{mod,tests}.rs`, `src/iana/mod.rs`, Apache 2.0 LICENSE. | COSE_Sign1 signs one payload with protected headers. ESP256 (-9) fixes P-256 and SHA-256. coset delegates actual signature operations to a callback. Require verified signing and verification providers, strict headers and pinned key. An age recipient can create a new archive. Archive decryption alone cannot identify its author. |
| RP10 P | [TLS working group revision](https://raw.githubusercontent.com/tlswg/tls13-spec/master/draft-ietf-tls-rfc8446bis.md) `d1c27ac52389`, Exporters and security analysis. [OpenSSL API](https://raw.githubusercontent.com/openssl/openssl/master/doc/man3/SSL_export_keying_material.pod) `c32d7fdc593d`, labels and contexts. [rustls 0.23.49](https://static.crates.io/crates/rustls/rustls-0.23.49.crate), [index](https://index.crates.io/ru/st/rustls) Dec 11, b222836, `src/conn.rs`, client raw key tests, LICENSE-MIT and [API tests](https://raw.githubusercontent.com/rustls/rustls/b2228364e2f5165f81be82d9d1e8f871a22cf190/rustls/tests/api.rs). | The normal TLS 1.3 exporter supports label and context. rustls rejects calls before handshake completion. Its default features also include TLS 1.2 and logging. Restrict the trial to TLS 1.3, std and the selected crypto provider. Exporter context must cover application identities. A short display alone is unsuitable as the sole channel binding. |
| RP11 P | [English list](https://raw.githubusercontent.com/bitcoin/bips/master/bip-0039/english.txt) `2f5eed53a472` and [BIP-39](https://raw.githubusercontent.com/bitcoin/bips/master/bip-0039.mediawiki) `afcbcbed36fe`, word indices and MIT terms. | Use only the fixed display dictionary. Six words are outside the mnemonic scheme. No wallet, seed or passphrase semantics. Verify redistribution notices and accessibility before inclusion. |
| RP12 P | [Update Framework](https://raw.githubusercontent.com/theupdateframework/specification/master/tuf-spec.md) `87c7136231b8`, rollback and freeze checks. | Prior trusted versions detect rollback and trusted time can bound expiry. A signature alone cannot establish the latest version. Apply the distinction to recovery. TUF itself is an update reference. |
| RP13 P | [Web Crypto security considerations](https://raw.githubusercontent.com/w3c/webcrypto/main/spec/Overview.html) `d6fb0d30dec0`, [Web Locks](https://raw.githubusercontent.com/w3c/web-locks/main/index.bs) `9aa2b5e625a7`, [IndexedDB](https://raw.githubusercontent.com/w3c/IndexedDB/main/index.bs) `98ca68a462e3`, [Storage](https://raw.githubusercontent.com/whatwg/storage/main/storage.bs) `2617969b9b9f`. | Injected script can exercise keys. Exclusive locks coordinate cooperative contexts. Transactions are atomic, strict durability is a hint and persistent storage requires browser support and permission. None establishes secure application delivery or surviving eviction. |

Archive checks X. Compared archive SHA-256 with the `cksum` in the matching sparse-index version for age, coset, rustls and RP5 mls-rs. All four matched. Normal nonoptional declarations in those records numbered 24, 2, 5 and 16. This excludes optional and transitive resolution. Isolate pairing, signer and archive dependencies in sync builds. Preserve available MIT license texts for age and rustls and Apache 2.0 terms and applicable notices for coset. Verify complete graphs, provider support and cryptographic review at release. No code or dictionary was copied into this package.

RX2 X. Can the exact English list represent six independent 11-bit indices without duplicate entries? Downloaded RP11 to `blist` and checked the following expression using Python.

```python
words = open('blist').read().splitlines()
print(len(words),len(set(words)),len(set(w[:4] for w in words)))
```

Observed `2048 2048 2048`. The nominal display has 66 bits. This check measures neither authentication strength nor human comparison accuracy.

I and D. An MLS PrivateMessage lacks a reusable application file key for the proposed recovery wrap. Retaining sender ratchets in backups or enrolling a permanent recovery device would create restore and rotation hazards. Keep the MLS tail and replace only checkpoint bulk framing. Use one standard age archive with a fresh group-side recipient delivered through MLS and a separate offline recovery recipient. Verify a signed descriptor against an independent pin. This avoids a second full snapshot and keeps the old MLS state out of recovery. An MLS-only snapshot plus separate encrypted backup is the fallback if the selected format fails review. Reprice and specify atomic publication of both before adopting it.

U and F. None of these sources verifies the composition, delivery trust, browser providers, crash safety or a release build. The hybrid age label gives no system-wide post-quantum guarantee. [SY-08](../replication.md) requires independent review, fixtures and recovery drills before activation.
