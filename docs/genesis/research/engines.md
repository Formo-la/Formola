# Choose one issue authority

## ENG-01 (D) · Formola engine and adapters

The updated [authority map](../architecture.md) and [consumer tests](../fixtures.md) make ownership binding under ARC-01 and ARC-06. ENG-01 covers the reuse decision. No renderer selection changes this boundary.

Use a small Rust domain over the local transactional store. Reuse storage and protocol components directly. Keep tracker implementations out of the dependency graph. Both leading candidates expose real Rust APIs. Their existing semantics conflict with the conditional edit contract. Their current packaging also fails the minimal build requirement.

| Option | Valuable work already done | Cost to meet the contract | Recommendation |
| --- | --- | --- | --- |
| Lait 0.4.8, closest complete product | Issue documents, derived list rows, local requests, live invalidations, TUI, agent parity, membership | Split transport and shells, add write preconditions, change scalar merge, adapt persistence and key lifecycle, revalidate replication on browser and hosted relay | Reference the control and test patterns |
| Grite 0.5.3 core alone | Embeddable projections, hashes, history replay, dependency queries | Replace the conflict policy, remove source parsers and maintain writer and migration semantics. Omitting Git loses the coordination tools | Reference projection tests and rebuilds |
| Grite Git and IPC crates | Repository locks, snapshots, sync, daemon client | Requires a Git history for the collaboration model. IPC client is Unix specific. Adds a second persistence path | Reject for the default product |
| `beads_rust` 0.7.6 | Advertised local database and JSONL approach | Distribution restrictions conflict with an openly reusable, agent-neutral product | Reject at license screening |
| Domain plus embedded database | Database supplies transactions, locking and recovery | Own small issue rules, revision and import contracts, then replication and UI. Avoid adapting two incompatible histories | Adopt the composition |

A wrapper around Lait would still inherit the merge semantics and unconditional dependencies. A fork that replaced those, its file boundary and its synchronization would own the riskiest changes while tracking upstream migrations. This choice gives up an existing board, presence and agent interface. None is needed for the first local proof. If an upstream split becomes viable, evaluate it before expanding the domain. Offer separable improvements upstream only under separate authorization. For demonstrated user demand, consider an explicit, one-way import through a versioned export. Preserve source references and show mapping losses. Never dual-write live issue state.

Acceptance is prospective.

- M · Machine checks compare the minimal build graph with the permitted features and replay the same stale edit, duplicate request and restart through the library and external client.
- H · Human review must account for each conflicting value, storage upgrade and applicable notice before a replacement. Reopen this decision with a supported minimal library, export and rollback fixtures, offline startup, compatible conflict handling and measured build and resource costs.

## Inspect the foundations

All sources here were accessed 2026-12-13. P records primary material. Distinguish upstream claims from inspected code. X records a local check, I an inference, U an unknown and F future validation. References to source paths below are within the cited release or commit.

### Lait

P L1 · [Registry index](https://index.crates.io/la/it/lait) and [published source](https://static.crates.io/crates/lait/lait-0.4.8.crate). The latest visible non-yanked release was 0.4.8 on July 13, after four other versions on July 12 and 13. Both `Cargo.toml` and `Cargo.toml.orig` name `github.com/Nixie-Tech-LLC/lait` as canonical. The original manifest explicitly identifies it as source of record. `.cargo_vcs_info.json` gives `344e33b66101f091ea21f2dc99e95bb2187cf4b5`. The public repository, API and commit page returned 404 here. The requested docs.rs package and library paths and crates.io API were inaccessible (403). The checksum-matched crate includes the library, source docs, tests and both license texts. U · current repository availability, active maintenance, release binaries and post-publication changes. A 404 does not establish abandonment.

P L2 · Library and control. `src/lib.rs` exposes `store`, `tracker`, `control` and `dto`. The in-process tests in `src/tracker.rs` open a store, supply identity, seed and clock, then call `Tracker::handle` with a `Request`. It returns a response and optional dirty set. This path can bypass IPC. `Request::IssueEdit` carries a reference and optional fields without an expected revision. Wrapping a read before a write would require coordinating every writer.

`src/control.rs` implements newline-delimited JSON requests and a subscription for invalidations on Unix sockets or Windows pipes. `src/dto.rs` sets schema version 1. `src/node.rs` in `run_daemon` awaits `endpoint.online()` before binding the control listener. The headers of `tests/control_plane.rs` and `tests/two_node_sync.rs` describe network requirements. I · the stock daemon cannot be the foundation of a guaranteed offline cold start. Take the reset-on-stale-cursor idea and the command coverage checks in `tests/mcp_parity.rs`.

P L3 · Persistence and replication. `src/issue.rs` uses Loro last-writer-wins leaves for title, status and priority, plus mergeable text for the description. The issue document is authoritative. `Tracker::recompute_all_rows` loads issue files into a map and restores catalog rows at open. `src/store.rs` syncs temporary files before rename and attempts a Unix parent flush. Whole issue and catalog snapshots are separate writes. Local Git checkpoints are optional and deferred. Git does not transport the edits. I · cold opening and snapshot rewrite costs need scale measurements. Rebuilding a row differs from atomically committing a mutation and retry record.

`src/sync.rs` exchanges membership then catalog and document differences over iroh. `src/acl.rs`, `src/crypto.rs` and `src/tracker.rs` implement signed membership operations, recipient envelopes and epoch-based payload encryption. The in-process `e2ee_membership_gates_decryption` test covers admission and removal for subsequent content. `tests/convergence.rs` generates concurrent operations across replicas. These are useful cases to reproduce. The README's timing and security claims were not reproduced. `docs/ARCHITECTURE.md` §§2 and 3 call for independent review. `docs/SCHEMA.md` §9 describes additive keys and rename operations. The 0.4.6 changelog calls for coordinated wire upgrades. U · interoperability with long-offline clients and suitability of the security protocol for this service.

### Grite

Link check, 2026-12-14. GitHub redirected the original repository to `tokenshore/grite`. The links below follow that move. The recorded commits and original archive command remain unchanged.

P G1 · [Project](https://github.com/tokenshore/grite), [tag](https://github.com/tokenshore/grite/tree/v0.5.3), [release metadata](https://api.github.com/repositories/1133865723/releases), [core index](https://index.crates.io/li/bg/libgrite-core) and [published core](https://static.crates.io/crates/libgrite-core/libgrite-core-0.5.3.crate). The GitHub release is dated May 7. The May 9 crate records [a distinct source commit](https://github.com/tokenshore/grite/tree/b4c772f45c9dfa550e5260aa3d488c01424117e4). Inspection below uses [main at 33afee09](https://github.com/tokenshore/grite/tree/33afee09adda9e7e5be464e846bca800da56212c), dated July 2. The core source matched the packaged source (X1). The daemon and CLI differ from the tag. The project site at `grite.neullabs.com` was blocked (403). [Optional context proposal](https://github.com/tokenshore/grite/pull/23) was open. Do not count it as shipped.

P G2 · `crates/libgrite-core/src/lib.rs` exposes `GriteStore`, `LockedStore`, `IssueProjection`, event types, signing and exports. `store/mod.rs` supports opening a path independent of Git, an exclusive file lock, insertion, filtering, flush and deterministic rebuild. The core README shows event construction. Actual `types/event.rs` and `projection.rs` use `IssueUpdated` with optional title and body. The README's table of separate change variants is unreliable as an API specification.

The version tuple orders title, body and state by timestamp, actor and event ID. The projection inserts or removes labels directly. For one label, add then remove and remove then add yield different states. Rebuild sorts events deterministically. `test_apply_labels_commutative` adds and removes different labels. I · the bare projection is unsuitable as an arbitrary-order merge rule. Require same-label permutations and compare incremental state to replay. A deterministic winner can also conceal a concurrent title edit.

P G3 · In `crates/grite/src/commands/issue.rs` and `event_helper.rs`, creation flushes sled before a Git append that can fail with a warning. `commands/doctor.rs` and `commands/sync.rs` address legacy actor databases and empty-log backfill. See [shared store migration](https://github.com/tokenshore/grite/pull/20) and [backfill change](https://github.com/tokenshore/grite/pull/21). Recovery planning must account for both copies.

`libgrite-git/src` contains CBOR chunks in `refs/grite/wal`, snapshot management, pull and push with replay of unique local events, and renewable locks with expiry. `libgrite-core/src/signing.rs` allows optional Ed25519 verification. Hash checks and signatures provide integrity tools. The inspected Git chunk encoding supplies no content confidentiality. A Git remote holding these chunks is outside the hosted trust model. Expiring Git locks cannot authorize offline changes. The lock tests and `libgrite-core/tests/stress_store.rs` suggest useful contention cases. In `libgrite-git/tests/stress_wal.rs`, single-actor concurrent append checks that some writes succeed. For Formola, reconcile every accepted write against recovered state.

## Verify adoption costs

X1 · To test whether features can isolate a minimal engine, the registry check below matched each archive to its checksum and counted normal dependency declarations and lock entries. Neither manifest offers optional normal dependencies. Comparing the packaged Grite core `src` with the same directory in the pinned [main archive](https://codeload.github.com/neul-labs/grite/tar.gz/33afee09adda9e7e5be464e846bca800da56212c) returned an empty recursive diff.

| Package | Declared Rust minimum | Normal dependencies, optional | Lock entries | Source archive bytes |
| --- | --- | --- | --- | --- |
| lait 0.4.8 | 1.91 | 34, 0 | 608 | 280,253 |
| libgrite-core 0.5.3 | 1.75 | 28, 0 | 135 | 53,123 |

Reproduce in an empty research directory with Python 3.11 or later. The archive digest selects the exact index record even if more releases appear.

```sh
curl -fsSL https://index.crates.io/la/it/lait -o lait.index
curl -fsSL https://static.crates.io/crates/lait/lait-0.4.8.crate -o lait.crate
curl -fsSL https://index.crates.io/li/bg/libgrite-core -o grite.index
curl -fsSL https://static.crates.io/crates/libgrite-core/libgrite-core-0.5.3.crate -o grite.crate
curl -fsSL https://codeload.github.com/neul-labs/grite/tar.gz/33afee09adda9e7e5be464e846bca800da56212c -o grite.tar.gz
python3 - lait.index lait.crate grite.index grite.crate <<'PY'
import hashlib, json, pathlib, sys, tarfile, tomllib
for index, archive in zip(sys.argv[1::2], sys.argv[2::2]):
    blob = pathlib.Path(archive).read_bytes()
    digest = hashlib.sha256(blob).hexdigest()
    row, = [r for r in map(json.loads, open(index)) if r["cksum"] == digest]
    deps = [d for d in row["deps"] if d["kind"] == "normal"]
    with tarfile.open(archive) as src:
        lock = src.extractfile(f"{row['name']}-{row['vers']}/Cargo.lock")
        print(row["name"], row["vers"], len(deps), sum(d["optional"] for d in deps),
              len(tomllib.load(lock)["package"]), len(blob))
PY
tar xf grite.crate
tar xf grite.tar.gz
diff -rq libgrite-core-0.5.3/src grite-33afee09adda9e7e5be464e846bca800da56212c/crates/libgrite-core/src
```

Counts include target-specific declarations. Lock entries include development and platform packages. Neither count measures linked bytes. No upstream builds, tests, memory or latency measurements ran.

- L1 includes Loro 1.13.6, iroh 1.0.0-rc.1, full Tokio, Ratatui, MCP and self-update in one package. The README claims Linux, macOS and Windows support. Its published crate excludes the viewer and CI.
- G1 includes sled and ten Tree-sitter language grammars in the core. The Git crate adds vendored libgit2 and OpenSSL. The versioned IPC client explicitly requires Unix in `libgrite-ipc/src/client.rs`. CI names Ubuntu and macOS. Release metadata reports 12,205,091 bytes for the x86_64 Linux GNU tarball, a compressed distribution unrelated to the core alone.
- I · neither native filesystem and transport stack fits a browser or a minimal Worker relay intact. Browser and Worker compatibility remain unverified. F · measure stripped artifacts, required runtimes, cold load, resident set, rebuild and recovery together before revisiting.

### Check distribution rights

P G4 · L1 contains `LICENSE-MIT` and `LICENSE-APACHE` under MIT OR Apache-2.0. Grite declares MIT and supplies a [repository license](https://github.com/tokenshore/grite/blob/33afee09adda9e7e5be464e846bca800da56212c/LICENSE). Its core crate omitted the standalone license file. The MIT route permits redistribution for both, subject to preserving copyright and permission notices with copies or substantial portions. Source inspection alone introduces no shipped dependency. Preserve actual notices in any later distribution and review transitive terms separately.

P G5 · [Alternative index](https://index.crates.io/be/ad/beads_rust) and [0.7.6 package](https://static.crates.io/crates/beads_rust/beads_rust-0.7.6.crate), October 15. Its `LICENSE` adds party-specific restrictions. The MIT heading alone cannot clear reuse. Stop at that gate.

## Test the positioning

### ENG-02 (R) · Product research

D · Genesis 2 targets people building software. Test “Issues that stay small until you select one.” against observed selection, branch handoff and terminal review. Use the [five sections](../README.md) to test discovery. A competitor API cannot show that people will switch. Optional numbered two-week cycles start off. A workspace may choose them for planning without introducing a required field, velocity calculation or dashboard.

Treat demand for a quieter tool as a hypothesis. Keep capture focused on a title with details on demand. Test named filters over existing fields before considering additional configuration. A saved view should change how work is found without changing who owns it or what it means.

| Evidence, accessed 2026-12-13 | What the source establishes | Design inference |
| --- | --- | --- |
| P M1 · [Linear SDK 104.2.0](https://registry.npmjs.org/@linear/sdk/-/sdk-104.2.0.tgz), `dist/index-BIx7r7sR.d.mts`, `IssueCreateInput` and `CustomViewCreateInput` | Creation requires a team ID. Cycles, templates and delegation are optional. A named view can reuse an issue filter | Keep issue vocabulary and fast return to a filtered list. Offer cycles on demand. Keep both cycles and team setup outside capture prerequisites |
| P M2 · [Notion SDK 5.35.0](https://registry.npmjs.org/@notionhq/client/-/client-5.35.0.tgz), `build/src/api-endpoints/data-sources.d.ts` and README query example | Queries support sorts and filters. The property model includes relations, rollups and formulas | Use sorting and filtering where they serve retrieval. Exclude the general database builder and formula language |
| P M3 · [Migration signal](https://github.com/black-atom-industries/.github/issues/20) and [import request](https://github.com/linear/linear/issues/974) | Public reports identify label cleanup after leaving Linear and the value of retaining external references when entering it | Ask about migration costs in either direction. Two selected reports cannot measure satisfaction or market share |

The Linear issues and Notion views help pages were inaccessible here (403). The first two records describe APIs. They cannot establish historical interface quality, task speed or perceived complexity. A [public issue search](https://api.github.com/search/issues?q=is%3Aissue+%22Linear.app%22+%22bloated%22+in%3Abody&per_page=30) returned one match about workflow documentation. A [migration search](https://api.github.com/search/issues?q=is%3Aissue+%22migrating+from+Linear%22+%22issues%22+in%3Abody&per_page=10) mixed actual migration reports with unrelated uses of the word linear. These searches select for public development work and miss private teams.

F · Human review. Recruit current and former tracker users who build software. Include nontechnical tasks as a vocabulary regression check. Ask each to show a recent capture, a search and a handoff before mentioning simplicity. Compare equivalent tasks on familiar and proposed surfaces in counterbalanced order. Record time, mistakes, lost context, missing features, reasons to stay and willingness to try an import. If setup or migration dominates, address that before adding views. Drop a view if people cannot recover the same list or explain its scope. Publish no migration or speed claim from this research.
