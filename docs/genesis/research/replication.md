# Replication evidence

All sources below were retrieved on 2026-12-13. P records inspection, I marks interpretation, X marks a small check. See the [replication decision](../replication.md) for the proposed product behavior. Research tested neither a network nor a production library.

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
| RP7 | [AWS-LC provider 0.28.1](https://static.crates.io/crates/mls-rs-crypto-awslc/mls-rs-crypto-awslc-0.28.1.crate), [index](https://index.crates.io/ml/s-/mls-rs-crypto-awslc) Dec 10 at RP5 commit. [WebCrypto provider 0.16](https://static.crates.io/crates/mls-rs-crypto-webcrypto/mls-rs-crypto-webcrypto-0.16.0.crate) with dual license declaration | Both `src/lib.rs` list P256_AES128. Native also lists CURVE25519_AES128. Web provider experimental per RP5, lacks suite 1 in the inspected list. Native default non-FIPS links C code. The sys archive's `builder/main.rs` selects between cc and CMake paths with optional binding generation. [aws-lc-rs 1.19](https://static.crates.io/crates/aws-lc-rs/aws-lc-rs-1.19.0.crate) and [aws-lc-sys 0.47](https://static.crates.io/crates/aws-lc-sys/aws-lc-sys-0.47.0.crate) exact dependencies from provider manifest. | Integrate native provisionally. Defer browser enrollment pending an adequate provider and delivery model. No crypto dependency on the host beyond service authentication and transport. |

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
