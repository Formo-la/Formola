# Storage, protocols and optional adapters

## Current scope

Keep SDB1 to SDB4 for [DATA-03](../storage.md). The [new browser experiment](web.md) exercises abort timing and Wasm call placement. Retain IndexedDB. Private stdio remains the desktop and trusted client boundary. Only a separately granted [optional remote adapter](channel.md) can receive machine calls. The [OpenCode trial](opencode.md) refines EXT3. Neither introduces a daemon into the local path.

## Decision matrix

Apply [SE-06](../../../governance/snapshot/chapters/engineering.md). The following D recommendations depend on the P evidence below. Package costs are source observations and hypotheses. Native build, linked bytes, migration, diagnostics and integration behavior require [measurement](../budgets.md). No production graph was resolved.

| Foundation | I · fit, costs and exit path | Recommendation |
| --- | --- | --- |
| SQLite 3.55.0 with rusqlite 0.44.0 | Mature transaction, WAL and backup facilities. Relational constraints and indexed pages leave conflict semantics to Rust. A C build and bundled extensions increase compilation and potential footprint. No provider persistence assumptions. Exit via versioned export. | Adopt SDB1 to SDB3 for installed adapters. Pin compatible pair and rerun migration suite per update. |
| redb 5.0.1 | Pure Rust, real multi-process support on target systems. Attractive if the C toolchain dominates. Requires more hand-built secondary indexes, integrity tooling and migration work. No automatic issue merge. | Reject for now. Benchmark under identical durability and schema load if size gate fails. |
| Standalone file log, Git, another tracker | Log needs cross-process locks, recovery, query indexes and compaction. Git adds reference, repository and merge assumptions. A checksum does not provide confidentiality. See [tracker study](engines.md). | Reference replay tests. Keep event history inside one local transaction. |
| IndexedDB vs SQLite Wasm | Origin storage and overlapping transactions with no C runtime. Needs a second storage adapter and status for eviction. Shipping SQLite adds a binary, file mapping and browser concurrency work. Neither option removes origin risk. | Adopt IndexedDB. Change only behind conformance fixtures. |
| serde_json + JSON Schema 2020-12 | Portable, inspectable, predictable framing with size limits. Extra bytes over binary and duplicate-key handling need tests. No dynamic RPC framework required. | Adopt the wire format. Use typed deserialization with duplicate detection. Retain schema and fixtures if library changes. |
| Private stdio vs socket broker | Already available on desktop. A dedicated child avoids public listeners and version races. Requires child supervision, backpressure and database coordination. A broker would add discovery, upgrade and cross-client authorization. | Adopt child stdio. Revisit for demonstrated need for shared background work. |
| wasm-bindgen | JS glue around Rust decisions. Matching CLI, generated artifacts and module size cost. IndexedDB and host UI remain separate. | Integrate for web only after matched-version fixture. Preserve a byte-oriented interface if replaced. |
| Git CLI, GitHub REST, MCP | Keep integrations outside the engine. Git requires a local tool, REST introduces network permission and limits, MCP needs a separate negotiation lifecycle. | Integrate first two on demand. Use MCP over local stdio for the scoped assistant bridge. See [integration evidence](powers.md) for updated permissions and constraints. |
| Wasmtime vs ordinary processes | Imported capabilities can constrain a Wasm guest, at substantial host/runtime and ABI cost. A process isolates faults but ambient OS rights limit confinement. | Defer Wasm. Use reviewed local tools only. See [extensions](../extensions.md). |

## Evidence register

Fetched 2026-12-13. P records primary sources. Digest prefixes are SHA-256 of the exact returned bytes. Mutable branch heads can move. The SQLite site rejected access (403). Used the project source mirror and the actual bundled artifact. Registry API access was restricted. The sparse index and published archives were available.

| P | Source and digest | What was checked |
| --- | --- | --- |
| SDB1 | [Pager](https://raw.githubusercontent.com/sqlite/sqlite/version-3.55.0/src/pager.c) `e6926e256b41`, [WAL tests](https://raw.githubusercontent.com/sqlite/sqlite/version-3.55.0/test/wal.test) `4236885cbfeb`, [WAL implementation](https://raw.githubusercontent.com/sqlite/sqlite/master/src/wal.c) `baff5a6c5a31` | SQLite 3.55.0 pager.c on WAL FULL per commit vs NORMAL, WAL regression harness, master wal.c on checksums, writer and checkpoint locks. Master is supplemental. |
| SDB2 | [SQLite license](https://raw.githubusercontent.com/sqlite/sqlite/master/LICENSE.md) `c9053892d578`, [SQLite header](https://raw.githubusercontent.com/sqlite/sqlite/master/src/sqlite.h.in) `ea9263c8222a` | Project public domain dedication covers the amalgamation, not every build tool. Public header documents transactions, backup lifecycle and errors. |
| SDB3 | [rusqlite index](https://index.crates.io/ru/sq/rusqlite) `15ede5946c44`, [rusqlite source](https://static.crates.io/crates/rusqlite/rusqlite-0.44.0.crate) `18c59678a939`, [sys index](https://index.crates.io/li/bs/libsqlite3-sys) `1d707b33771c`, [sys source](https://static.crates.io/crates/libsqlite3-sys/libsqlite3-sys-0.41.0.crate) `7afda52a0fe6` | Dec 10 releases rusqlite 0.44.0 and libsqlite3-sys 0.41.0. MIT texts inspected. src/transaction.rs exposes transaction_with_behavior and rollback tests. src/backup.rs has Backup::step and attached backup tests. sys sqlite3.h pins 3.55.0. build.rs enables FTS5 and RTREE even when unused. |
| SDB4 | [redb index](https://index.crates.io/re/db/redb) `3407fcb5a79e`, [redb source](https://static.crates.io/crates/redb/redb-5.0.1.crate) `ef6032b210f6` | Dec 2 redb 5.0.1. MIT or Apache-2.0 files. src/db.rs on concurrency modes and platform limits, README transactions, tests/multiprocess_tests.rs and crash_consistency.rs present. |
| WEB1 | [IndexedDB](https://raw.githubusercontent.com/w3c/IndexedDB/main/index.bs) `98ca68a462e3`, [Storage](https://raw.githubusercontent.com/mdn/content/main/files/en-us/web/api/storage_api/storage_quotas_and_eviction_criteria/index.md) `0b6662b2fe05`, [Service workers](https://raw.githubusercontent.com/mdn/content/main/files/en-us/web/api/service_worker_api/using_service_workers/index.md) `47b8ac4320d6` | IndexedDB transaction scheduling, durability hint, blocked upgrades. MDN storage eviction, persistence requests and service worker cache lifecycle. A hint cannot guarantee disk durability. |
| WEB2 | [wasm-bindgen index](https://index.crates.io/wa/sm/wasm-bindgen) `c104340c8772`, [Bindings](https://static.crates.io/crates/wasm-bindgen/wasm-bindgen-0.2.130.crate) `a0181c14ddd6`, [Deployment](https://raw.githubusercontent.com/wasm-bindgen/wasm-bindgen/main/guide/src/reference/deployment.md) `d3fd86ce2026` | Oct 30 wasm-bindgen 0.2.130. src/lib.rs JsValue and attribute, std feature and external glue, upstream web target example. MIT or Apache-2.0 files. Packaged examples or docs cannot prove deployed browser compatibility. |
| API1 | [Meta-schema](https://raw.githubusercontent.com/json-schema-org/json-schema-spec/2020-12/schema.json) `41da76f5afb7`, [Test suite](https://raw.githubusercontent.com/json-schema-org/JSON-Schema-Test-Suite/main/README.md) `74cb92302efd` | 2020-12 meta-schema vocabularies and upstream validator test-suite structure. Test validator dialect and format behavior independently. |
| API2 | [serde_json index](https://index.crates.io/se/rd/serde_json) `b4f9b0408b01`, [JSON source](https://static.crates.io/crates/serde_json/serde_json-1.0.157.crate) `debc07d7854b`, [Process](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/std/src/process.rs) `365aeff8a2c8` | Dec 7 serde_json 1.0.157. src/de.rs from_slice, src/ser.rs to_writer, tests/stream.rs, MIT or Apache-2.0 texts. Rust 1.100.1 process docs explain pipe deadlock risk. |
| EXT1 | [git-rev-parse](https://raw.githubusercontent.com/git/git/master/Documentation/git-rev-parse.adoc) `79437f49103c`, [git-cat-file](https://raw.githubusercontent.com/git/git/master/Documentation/git-cat-file.adoc) `3a8971e70ef5` | Git rev-parse verify and end-of-options, cat-file object lookup. Use explicit approved working directory. |
| EXT2 | [REST schema](https://raw.githubusercontent.com/github/rest-api-description/main/descriptions/api.github.com/api.github.com.json) `9d7042f31b6b`, [API guidance](https://raw.githubusercontent.com/github/docs/main/content/rest/using-the-rest-api/best-practices-for-using-the-rest-api.md) `7e553b6f693b`, [Permissions](https://raw.githubusercontent.com/github/docs/main/content/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens.md) `26e9215a3553` | GitHub REST OpenAPI info 1.1.4 issues/get, best practices on conditional requests and rate limits, fine-grained token scope and limitations. Recheck endpoint API version on adoption. |
| EXT3 | [MCP transports](https://raw.githubusercontent.com/modelcontextprotocol/modelcontextprotocol/main/docs/specification/2025-11-25/basic/transports.mdx) `a247fdbb3cc2`, [Wasmtime](https://raw.githubusercontent.com/bytecodealliance/wasmtime/main/docs/security.md) `7871ae2e549e` | MCP 2025-11-25 stdio uses newline JSON-RPC with separate diagnostics. Wasmtime security notes describe the host and capability boundary. No adherence or sandbox guarantee follows. |
| PR1 | [Astro telemetry](https://raw.githubusercontent.com/withastro/astro/main/packages/telemetry/src/index.ts) `aa3c7b96c98b` | Astro telemetry source includes configurable collection, arbitrary payload type and session identity. Reference opt-out mechanics. Decline that payload freedom and linkage here. |

X · Compared SHA-256 for all five downloaded Rust archives with the respective version lines in the index. All matched. Normal, nonoptional dependency declarations in index order for rusqlite, sys, redb, serde_json and wasm-bindgen were 5, 0, 2, 5 and 3. These exclude build dependencies and optional expansion. The sys build still needs a C compiler. Use `default-features = false` with `bundled` and `backup` on rusqlite. Retain the MIT texts, and choose MIT for dual-licensed wrapper dependencies where available. The SQLite engine dedication does not clear incidental assets. No vendoring here. Check entire locked graph, generated glue, required tool distributions and platform licenses before release. Report defects upstream before considering narrow patches.

Research commands included `curl -sSL` downloads, `tar -xzf` on the archives, `rg` on code and tests and `sha256sum --check`. To reproduce the package check substitute a downloaded archive, a single version row and local name for the corresponding artifact. For example, in a temporary directory with the fetched first index saved as `rustsql` and archive as `rcrate`, run `jq -r 'select(.vers=="0.44.0") | .cksum+"  rcrate"' rustsql | sha256sum --check`. No upstream suite or Rust build ran in this investigation.

## X · Can clients avoid a broker?

Test whether a contending writer is refused and whether lost process state exposes only half of a local edit and receipt. Linux, Python 3.12.14, bundled runtime SQLite 3.53.1. Executed the following body with `python3 probe` in scratch.

```sh
python3 - <<'PY'
import sqlite3 as db, tempfile, pathlib, subprocess, sys
with tempfile.TemporaryDirectory() as d:
    p = str(pathlib.Path(d)/"test.db")
    a = db.connect(p, timeout=0, isolation_level=None)
    print(db.sqlite_version, a.execute("PRAGMA journal_mode=WAL").fetchone())
    a.executescript("PRAGMA synchronous=FULL; CREATE TABLE t(rev); INSERT INTO t VALUES(1); CREATE TABLE receipts(id PRIMARY KEY);")
    a.execute("BEGIN IMMEDIATE")
    b = db.connect(p, timeout=0, isolation_level=None)
    try: b.execute("BEGIN IMMEDIATE")
    except db.OperationalError as e: print(e.sqlite_errorname)
    a.rollback()
    a.close()
    b.close()
    for commit in (False, True):
        sql = "PRAGMA synchronous=FULL; BEGIN IMMEDIATE; UPDATE t SET rev=2 WHERE rev=1; INSERT INTO receipts VALUES(9);"
        if commit: sql += "COMMIT;"
        child = "import sqlite3,sys,os; c=sqlite3.connect(sys.argv[1]); c.executescript(sys.argv[2]); os._exit(17)"
        assert subprocess.run([sys.executable,"-c",child,p,sql]).returncode == 17
        c = db.connect(p, isolation_level=None)
        print(c.execute("SELECT rev,(SELECT count(*) FROM receipts) FROM t").fetchone())
        if commit: print(c.execute("UPDATE t SET rev=3 WHERE rev=1").rowcount)
        c.close()
PY
```

Observed WAL, SQLITE_BUSY, (1, 0), (2, 1) and a zero-row stale update. A conflicting connection was busy. An uncommitted process exit left neither change. A committed exit retained both. This supports one transactional writer protocol across independent clients. It tests two connections for contention and a sequential child exit for recovery. It cannot establish power-loss behavior, performance, network filesystem safety or results on 3.55.0. Repeat with two real processes on every supported filesystem before accepting the shipping build.

## Check the desktop and link boundaries

P · Inspected 2026-12-18. SHA-256 prefixes identify mutable responses.

| Evidence | Observation | D · consequence and pending proof |
| --- | --- | --- |
| PL1 · [KeyboardShortcuts](https://raw.githubusercontent.com/sindresorhus/KeyboardShortcuts/main/Sources/KeyboardShortcuts/KeyboardShortcuts.swift) `8acc06d6b433`, [MIT](https://raw.githubusercontent.com/sindresorhus/KeyboardShortcuts/main/license) `5c932d88256b` | Registration depends on active handlers and a configured shortcut. Removing the hotkey releases the registration. | Trial the existing Swift package under ARC-04 before custom event handling. Require measured on-device registration failure reporting, unregister, input-source and OS-version tests. Reject broad keyboard capture. No automatic launch at login. |
| PL2 · [HTTP Semantics](https://raw.githubusercontent.com/httpwg/http-core/main/rfc9110.xml) `22797e1c392d`, request target and Disclosure of Fragment after Redirects | Request targets exclude fragments. User agents, scripts, extensions and redirect targets can still see them. | Use a fixed route, deny cross-origin redirects and third-party script, set no-referrer and test history, service-worker fetches, telemetry, logs and clipboard. No confidentiality guarantee for URLs. |

T-14 · Use `https://app.formo.la/open#<opaque-workspace-id>/<opaque-issue-id>` as a proposed shape. Use the configured trusted app origin for self-hosting. Accept only the canonical two IDs on this route. Do no work from arbitrary supplied origins. Resolve via the recipient's existing local membership, never by publicly querying an issue. Missing and forbidden share a nonrevealing response. Keep keys and titles in the view. Strip the fragment with history replacement before any sign-in navigation. Do not put it in return URLs, notifications or account state. A verified app association may open the same local route. W7 must record request traces on success, missing access, malformed links and attempted redirect. Private links neither enroll nor publish.
