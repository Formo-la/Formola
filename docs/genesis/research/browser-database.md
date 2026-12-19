# DATA-05 revisited on 19 December 2026

[Measured trials](../../qualification/runs/simplify-browser.md) · [Storage contract](../storage.md) · [prior platform evidence](platform.md) · [decision register](../decisions.md) · [disposable consumer](../../../apps/web/tools/comparison/compare.mjs)

## What a shared database would buy

The boundary to compare is an offline, verified edit and subsequent reopen of the same workspace. SQLite offers ordered point and range reads, atomic replacement, mature journaling, constraints, triggers and query planning. An indexed row per issue can replace immutable issue groups, sparse replacements, their merge and repacking. A single SQL transaction also removes the IndexedDB requirement to enqueue more work before the active callback yields. Those savings are material.

The authoritative [Rust reducer](../../../crates/formola-core) still owns rights, identity, revisions, conflict handling, continuation validity, history semantics, receipt and retry decisions. A B-tree alone cannot supply those decisions. Both implementations use the same [Wasm planner](../../../crates/formola-web/src/directory.rs), checked row codecs, bounded candidates, archive verifier and engine. An alternative SQL projection would need equivalence tests against all their queries and mutations. Both hosts need origin-safe selection, drafts, crash recovery, cooperative upgrades and trusted user-visible export. Neither path inherently gives durable retention, encryption or permission to sync.

## Sources and fit

Reviewed the maintainer [package and demos](https://github.com/sqlite/sqlite-wasm), [upstream build instructions](https://github.com/sqlite/sqlite/blob/master/ext/wasm/README.md), [make rules](https://github.com/sqlite/sqlite/blob/master/ext/wasm/GNUmakefile), [JS API sources](https://github.com/sqlite/sqlite/tree/master/ext/wasm/api) and shipped API declarations. Direct access to the [project pages](https://sqlite.org/wasm/doc/tip/about.md) and [persistence guide](https://sqlite.org/wasm/doc/tip/persistence.md) was refused by the network proxy. The implementation and distribution sources supplied the evidence. The [MDN guide source](https://github.com/mdn/content/blob/main/files/en-us/web/api/file_system_api/origin_private_file_system/index.md) and [filesystem standard](https://fs.spec.whatwg.org/) were available via their repositories. Synchronous OPFS access handles require a dedicated worker. Files belong to the origin, compete for quota and can disappear with eviction or site clearing. Persistent storage requests can be denied. A swap file for an explicit export has different semantics from a live database.

| Path | Consequence |
| --- | --- |
| [opfs](https://github.com/sqlite/sqlite/blob/master/ext/wasm/api/sqlite3-vfs-opfs.c-pp.js) | A worker uses a second asynchronous proxy to bridge synchronous SQLite calls. SharedArrayBuffer and Atomics require cross-origin isolation, including compatible opener and embedder policy and subresources. Competing connections need busy handling. |
| [opfs-wl](https://github.com/sqlite/sqlite/blob/master/ext/wasm/api/sqlite3-vfs-opfs-wl.c-pp.js) | Reuses the asynchronous half. Web Locks order lock requests, without eliminating isolation, lifetime or contention constraints. Neither variant was timed. |
| [opfs-sahpool](https://github.com/sqlite/sqlite/blob/master/ext/wasm/api/sqlite3-vfs-opfs-sahpool.c-pp.js) | The measured option preallocates synchronous handles. Four slots, one owning dedicated worker, fail-fast origin lock, preserved files on initialization failure. No isolation headers needed. Another tab must wait, take over after close or use a mediated writer. Pool growth and recovery add policy. |
| [Rust route](https://docs.rs/rusqlite/0.44.0/rusqlite/) | The locked rusqlite 0.44.0 feature `ffi-sqlite-wasm-rs` forwards to libsqlite3-sys 0.41.0 `bundled-wasm`. Its optional dependency permits [sqlite-wasm-rs 0.7.1](https://docs.rs/crate/sqlite-wasm-rs/0.7.1/source/README.md). That build uses C shims, memory by default, single-thread SQLite and separate [VFS support](https://docs.rs/sqlite-wasm-vfs/) including SAH pooling. Host functions or bindgen glue are needed. A build of the desktop crate would still depend on native file locking, private paths, directory synchronization and WAL behavior absent here. No bespoke VFS or unmeasured size claim. |

The official JS distribution wraps the upstream build and has an Apache-2.0 package license. The SQLite core is public domain. Current source builds need a Wasm-capable clang, a strip tool for release and the configured SDK. Emscripten is one option, with WASI SDK clang supported for the library. The prebuilt package avoids that compiler cost but adds a separately pinned runtime, worker glue, licenses, offline integrity, browser compatibility and updates. No trial dependency enters a product lock, cache or bundle. The earlier [web toolchain decision](web.md) stays in force.

## Test boundary

Build the browser package at [the baseline](https://github.com/Formo-la/Formola/commit/af33b6b7de923be8a8c6e313f5ac2ca1070dbd2e) in an isolated checkout. Copy just `apps/web/tools/capacity.py` and `apps/web/tools/comparison` from the reviewed revision into the checkout. Use [the exact corpus hashes and preparation](../../qualification/closure-browser.md#reproduction). Extract in a private empty temporary directory, then run from `apps/web` with the indicated absolute paths.

```sh
npm pack --ignore-scripts @sqlite.org/sqlite-wasm@3.55.0-build1 --pack-destination "$TMP"
(
  cd "$TMP" || exit 1
  echo 'cb8a26df81c9f9673922d58c09af23454ca6c38a4f0910db09ce38d5f3c1cacb  sqlite.org-sqlite-wasm-3.55.0-build1.tgz' | sha256sum -c - &&
  tar -xzf sqlite.org-sqlite-wasm-3.55.0-build1.tgz
)
for n in 100 10000 100000
do
  python3 tools/capacity.py "$TMP/$n.jsonl" "$n" --compare idb
  python3 tools/capacity.py "$TMP/$n.jsonl" "$n" --compare sqlite --sqlite-dist "$TMP/package/dist"
done
```

The SQL worker has one synthetic workspace. It reuses the literal records table and three counter triggers from [001](../../../crates/formola-store/migrations/001.sql), the larger capacity metadata definition from [003](../../../crates/formola-store/migrations/003.sql), separate binding metadata and 64 projection images. It checks cardinality against the catalog and trigger totals, verifies loaded rows and replaced pages, uses DELETE journaling with synchronous FULL, and replies only after COMMIT. A separate S experiment applies all four unmodified migrations to a second OPFS file. The NUL-delimited SQL fingerprint in native type/name order is `866aeeaeceb1ebc9bab742bbe1bed3b910ca947afa0b3a48da38c7f32e32a949` on both engines. The query plan uses `sqlite_autoindex_records_1` for the two-part primary key. Inserting a real packed history group fails the JSON expression index. The browser encodes multiple logical entries under one key. Sharing the whole schema would require changing the representation and retesting restore, queries and writes. No native migration runner or native projection implementation was reused.

The comparison excludes accounts, delegated authority, sync, assignment scans, full-state fallback, UI, authenticated device storage and a production worker supervisor. The SQL path has an extra worker hop and avoids the public Effect envelope's scheduling, deadlines and recovery mapping. IndexedDB runs the actual public client. Treat any SQL advantage as a reason to inspect redundant host work. The isolated prototype cannot be selected by a product caller.

## Decision 35

Keep IndexedDB for this release. The [trial](../../../apps/web/tools/comparison/sqlite.mjs) showed a genuine benefit for warm reads, writes and sparse search on M. The SQLite code can drop the issue packing algorithm and its maintenance writes. It still needs the Rust directory, logical history windows, integrity, worker protocol, browser ownership, backup and upgrade logic. The native projection is incompatible with actual browser rows. An exclusive owner refused the second tab. The alternatives change isolation or add a broker. No physical Safari or eviction evidence supports replacing the existing multi-tab contract.

On the identical release module the project packager measured 286,248 gzip bytes. The official SQLite Wasm alone is 909,466 decoded and 415,049 compressed. Their sum is 701,297 bytes against 286,720 for Wasm and 524,288 for the **whole route**. The distribution's three JS files add 188,516 compressed bytes before application glue and service worker, over 184,320. These figures use Python `gzip.compress(data, mtime=0)` as in [the packager](../../../apps/web/tools/package.py). Node's independent level-nine encoding in the trial returns 287,605 and 416,531 for the same baseline binaries. The approved packager decides the budget. A lean custom SQL build may differ. No version measured here fits, and even a zero-byte database would leave ownership and schema gaps.

The five required SQLite files including the license total 1,605,210 decoded bytes. With the 830,992-byte tarball already in memory, SHA-256 verification and Python tarfile extraction of those five members took 379, 401, 551, 468 and 384 ms on the busy host. This excludes network and browser compilation. Trial `prepareMs` measures only local file and schema staging. The official prebuild adds no local C compilation. A production variant would need its own artifact, CSP, worker and consistency tests on every affected release. There is no charge to current product CI for downloading SQLite Wasm.

Keep one database per browser origin. Remove the duplicate digest manifest from the current write format. The ordered, addressed image keys already commit to exactly the same 64 hashes. Retain verified reads of both legacy representations, check old data before converting it during a successful transaction, and preserve the ability to rebuild from verified primary rows. No dual write or unrelated migration product. Reopen the choice only with comparable single-runtime or smaller distribution evidence, multi-tab safety, actual conversion and recovery compatibility and supported-browser results under unchanged gates.
