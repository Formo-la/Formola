# Qualify the local clients

The [work packages](../genesis/work.md) assign a headless local workflow to W3, a separate native process boundary to W5, Effect to W6 and the browser's local engine to W7. The [profile](../genesis/README.md), Bible 4.0.0 at `2f8ce11cd1853f8b848bcc50eb3c79074b17eb61` and [local v2 contract](../../contracts/local/v2) govern this review. All exercises used disposable synthetic data. W3's local workflow works. W5 and W7 remain partial. The system has no browser enrollment or production shell.

## Findings by boundary

| IDs | Scope and disposition | Direct evidence and remaining limit |
| --- | --- | --- |
| W3 · F-02, F-03, API-01, API-03, ARC-01, ARC-04, G-06 | Verified for the trusted local command path | [Independent Python and Rust clients](../../tests/headless.py) create and edit, race a writer, observe a stale precondition, reconnect and retry the same intent. [Session](../../apps/cli/src/session.rs) owns pipe lifetime and routes through the store. Installation grants OS-level file access. A child process cannot constrain other code with that access. |
| W3 · API-02, API-04, COPY-01 to COPY-03 | Partial compatibility and recovery | The [protocol](../../crates/formola-protocol/src/lib.rs), [CLI](../../apps/cli/src/main.rs) and independent clients check framing, schema, deadlines and outcomes. Error prose, actual terminal interaction, cross-platform signal delivery and a general previous-major bridge remain outside this proof. The scoped v1 migration route is distinct from the SQLite layout change below. |
| W3 · API-05, ARC-06, PRIV-01 to PRIV-05 | Bounded to a trusted client | The normal child has no network listener or mediated external tool authority. A trusted peer can read the entire selected workspace. The [CLI guide](../../apps/cli/README.md) separates the opt-in path. Separate grant, plugin, provider and public-copy evidence is required for external recipients. |
| W3, W7 · API-06, K-02 | Partial | Full versus partial Rust query parity, count and continuation checks exercise the shared engine. Continuous scrolling, focus restoration, handling every provisional value and human comparison remain open. |
| W5 · ARC-03, ARC-04, SUR-01, UX-03, UX-06 | Partial, Apple checks blocked | [Swift tests](../../apps/mac/Tests/SessionTests/SessionTests.swift) include rejected frames, a wrong peer and two real children. [Session](../../apps/mac/Sources/FormolaProcess/Session.swift) owns child selection and teardown. Linux does not exercise Security.framework, signing, container permissions, macOS file notifications, sandbox behavior, window lifetime or accessibility. |
| W6 · F-06, TS-01 to TS-05 | Verified within the local browser package | [Boundary](../../apps/web/src/boundary.ts) bounds inputs, decodes unknowns, supplies platform services and preserves expected failures, defects and interruption. [Client](../../apps/web/src/client.ts) provides layers to one command runner and inspects the entire Exit. [Boundary tests](../../apps/web/test/boundary.test.ts) include denial, excess input, malformed shapes and interruption. Rust owns command recognition, field decisions and receipts. |
| W6 · TS-06, TS-07 | Partial | [Browser tests](../../apps/web/test/browser.test.ts) exercise simultaneous initialization, cancellation, busy paths, quota and loss of acknowledgment. One command and one advisory subscription per client, one retained connection and at most 128 pending writes bound ordinary work. A synchronous Wasm execution can overrun a deadline. The next callback guard can abort the transaction but cannot preempt Wasm. |
| W6 · TS-08 to TS-10, QA-07 | Verified locally, final matrix separate | Public Effect subpath imports, pinned stock and Effect checkers, locked generated bindings and [deliberate failures](../../apps/web/tools/negative.py). No logger receives a packet, raw browser error or cause through the adapter. The production host must also keep browser diagnostics, traces and external logging clear of private data. |
| W7 · ARC-05, DATA-04, DATA-05, COPY-02, PRIV-01 | Verified for the exercised Chromium local paths, incomplete at scale | Real transactions, competing tabs, corruption, cancellation, offline return, failed asset update, blocked upgrade, cleared origin, quota rejection and native JSON Lines import. Browser persistence remains revocable. The storage and timing findings below preclude a general capacity claim. |
| W7 · K-01, K-03, K-04, T-04, UX-04, SY-07, SY-08 | Partial link support, enrollment unavailable | Opaque private link parsing and local resolution only. The host must clear the fragment before subresource loading. No account token, sync grant, pairing, key custody, logout or publication route exists in the local adapter. Keep enrollment disabled. Safari, real phones, a production origin, signed delivery and authentication state transitions remain open. |
| W4, W5, W7, W11 · F-01, F-04, F-05, SUR-01 to SUR-04, PERF-01 to PERF-03 | Partial headless measurements | No TUI, renderer, native application, font package, public distribution or real device approval in this review. The test document contains only an adapter import. Source licensing, distribution and full-route costs require the separate release review. |

## What changed and why

1. The registry used ordinary JSON decoding and repeated lookups. Duplicate keys could silently hide a registration before the next save. [Registry](../../apps/cli/src/registry.rs) now validates one bounded snapshot per call through the strict decoder, including canonical IDs, selection, generation and slots. The caller cannot use a filename in place of a registered locator. Listing uses one manifest read and opens each requested store once. Cursors bind to the registration generation. The tests attempt duplicate names, an invalid registration identifier and a dangling selection, then check preservation of the original bytes. Oversized one-shot requests return `limit`. Pipe request deadlines include decoding, and startup rechecks cancellation and time after opening.
2. Layout 3 refused legacy stores during normal open. The trusted CLI now accepts [explicit backup-first upgrade](../../apps/cli/README.md) before ordinary open. A layout 2 CLI created and selected the synthetic sample. The candidate reported `incompatible` until upgrade. An occupied destination returned `conflict` and retained its content and layout 2 source. The command with another destination left `PRAGMA user_version` at 3 in the store and 2 in the backup. The entire `issue get COR-128` result matched before and after. Both the upgraded store and a separate restore of the backup into a fresh workspace passed verification. If verification following migration fails the outcome remains unknown. Stop other clients and use the backup for independent recovery. Never restore over live files.
3. Foundation accepted a duplicate key written once as an escape. The [Swift codec](../../apps/mac/Sources/FormolaProcess/Wire.swift) checks UTF-8, LF, depth and decoded key uniqueness before decoding. It rejects a simultaneous result and error, wrong identity, unknown workflow status in issue projections and an unbound operation receipt. It still permits additive result fields. Fail a malformed reply closed and reconcile a pending write with the exact retained intent, operation ID and incarnation. A missing result cannot grant a safe retry with fresh identity.
4. The old browser trusted same-length row substitutions. An independent IndexedDB probe changed a title from `Synthetic issue` to `Synthetic input` with the same byte count. The old client returned the changed title. [Format 2](../../apps/web/src/database.ts) binds each stored payload to its exact workspace, kind and key using SHA-256. A cold read checks the rows it needs. A warm read checks generation and physical count. Replaced rows are rechecked and an export reloads the complete snapshot. Authenticity, rollback protection and malicious origin code remain outside these checks. Stop on suspected corruption and restore a known-good export into a fresh workspace.
5. Opening database version 2 fences older writers. Existing version 1 rows have no prior digest. They require a complete Rust hydrate and validation before the first successful edit replaces that workspace's rows atomically. A test interrupts conversion after a successful request and checks that legacy rows survive the abort. Close old tabs first, retain a portable export and use a compatible client after the database version changes. Never delete a database as automatic repair.
6. All reads previously needed a readwrite transaction and a full cold projection. The Rust method table now selects read-only transactions. [Browser ABI](../../crates/formola-web/src/lib.rs) uses the shared Rust Segment for eligible local queries after checking the relevant records. The partial view refuses mutations and exports. It still loads all issues and people and counts history. Full hydration remains necessary for cold edits, receipt lookup, comments, history and export. The same generation may retain one complete or partial engine per client. A canceled opener releases its own interest in Wasm initialization without canceling a concurrent opener. A denied database does not prevent explicitly temporary read-only preview.
7. The native M fixture had 100,002 logical records. At 100,000 physical records the old browser layout could reject that many records even though their payloads totaled 63,030,021 bytes. A new physical row may hold both an event and its receipt for the same operation. Both are independently restored. Counting the LF separators yields 70,002 physical records and 63,060,021 payload bytes for that distribution. A bulk snapshot additionally groups up to 64 immutable history rows per page. For this distribution that leaves 40,471 records and 63,089,552 payload bytes. A single edit appends its history separately. The checked key of the final page supplies the logical change count, preventing a cursor from moving backwards after import. The Rust regression covers 130 entries, a later append, missing pages, malformed separators and a wrong digest. The browser compares a cold change cursor against the complete projection and follows a subsequent append. These record totals are calculations for the native snapshot. They exclude digests, keys, browser overhead and the differently sized imported copy. The 64 MiB transfer and encoded record budgets and 100,000 physical record cap still apply. History keeps its previous 100,000 logical upper bound even with packed snapshots. No guarantee covers M with larger fields or L. The native public command schema and the portable format are unchanged.

## Recheck and consume

Use the [CLI example](../../apps/cli/README.md), [Swift setup](../../apps/mac/README.md), [browser lifecycle](../../apps/web/README.md) and [private ABI guidance](../../crates/formola-web/README.md). Retain drafts, base revisions, workspace, incarnation and exact operation inputs outside short-lived clients. A refresh hint invalidates an observation. It does not prove a commit. Follow change pages from the last accepted cursor and rebuild on reset. Require a valid receipt after durable completion. On loss of a browser setup or import acknowledgment, `check_registry` means inspect the registry before trying again. The M timeout probe initially suggested checking a receipt even though there was no operation ID. This host-only recovery was corrected. Unknown writes through local v2 still return `check_receipt`. Only a known unchanged busy result can authorize bounded backoff. On loss of a write acknowledgment, reopen and check the original operation. Preserve stale and concurrent versions for explicit review.

Run from a clean checkout with the locked toolchains. Use the same target directory for the build and the independent Python clients. The browser instructions specify the Node, npm, Wasm and browser prerequisites.

```sh
python3 tools/check.py --graph
cargo test --locked -p formola-cli -p formola-protocol -p formola-web
cargo clippy --all-targets --locked -p formola-cli -p formola-protocol -p formola-web -- -D warnings
cargo build --locked -p formola-cli
cargo build --locked -p formola-store --example independent
python3 tests/headless.py
python3 tests/native.py
cd apps/web
npm ci --ignore-scripts --no-audit --no-fund
npm run check
npm test
```

The baseline assets matched all five hashes in the [archived build](../systems/runs/11591956a616b9bda41f76363e0214a37df90ba407df8e8d94d5d993cc600469.json). The independent review began from a clean detached `fd4e1fc` and advanced to `f9e1451` for layout 3 and the shared Segment. It used a separate Cargo output tree, offline dependencies, one build job, debug symbols disabled in dev, an already installed locked npm tree and Swift 6.2.3 for Linux. The initial Rust runs passed three protocol and three browser ABI tests plus the registry tests. The independent headless client passed, including deliberate pipe backpressure on Linux. Both Swift runs passed all four XCTest cases with two real peers. The Chromium and Effect run passed all ten tests in 147.20 seconds. The stock checker, Effect diagnostics, Biome and the forbidden import and floating Effect controls passed. An exploratory Clippy run raced removal of a disposable corpus generator. The final all-target check ran against the actual source tree and passed. The initial test harness used a replaceable `onsuccess` handler for the injected upgrade abort. A failed run exposed the overwritten handler. The test now attaches an independent listener. The integrated check must recreate dependencies and bindings from the lockfiles. No generated code belongs in source control.

## Cost and scale

The [raw observations](host-runs.json) are directional. The runner was a shared Linux 6.18.64 x86_64 VM with four CPU equivalents and 16 GiB cgroup memory. Rust builds, other browsers and storage exercises ran concurrently. CPU availability varied substantially between runs. Power, energy and reference device data were unavailable. These runs use Chromium 156.0.8078.79, Node 24.22.3, npm 11.19.1, Python 3.12.14, Rust 1.100.1 and wasm-bindgen 0.2.130. Neither the dedicated N100 nor the Mac reference was available. Keep [Genesis measurement and release gates](../genesis/budgets.md) open. The tests cover the nonvisual client and generated test document. They do not measure paint, accessibility, keyboard responsiveness or a shipping application. There is no simulated WAN result or 10-minute visible and minimized power trial here.

### S on the public adapter

Each new disposable 1280 × 800 context loaded the loopback document, opened a client, created 100 issues, issued two edits per issue and ran 100 warm pairs of first-page list and get. Every list returned 50 rows and counted 80 open issues. Each profile exported 269,106 bytes. Then a controlling service worker handled 100 offline navigations with a new client and a checked first query on each. A separate browser tab restart, fresh network install and reference keyboard timings remain unmeasured. Columns report median and nearest-rank p95 wall time in milliseconds. These are individual client observations without the full warmup, restored copies, 200 repetitions per operation or alternating reference series needed for ratification.

| Operation | Baseline median | Baseline p95 | First browser revision median | First browser revision p95 |
| --- | ---: | ---: | ---: | ---: |
| Create through commit | 30.10 | 89.40 | 106.05 | 293.20 |
| Update through commit | 27.10 | 65.90 | 98.80 | 280.10 |
| Warm issue list | 24.55 | 62.00 | 71.40 | 196.20 |
| Warm issue get | 19.40 | 51.20 | 64.35 | 177.40 |
| Cached navigation through checked first page | 944.26 | 1,628.89 | 1,787.20 | 2,792.43 |
| Open client within navigation | 91.35 | 280.00 | 272.20 | 632.50 |
| Registry within navigation | 34.40 | 108.10 | 88.90 | 338.90 |
| First query and close within navigation | 367.50 | 823.00 | 275.80 | 528.40 |

The complete load missed 600 ms on both runs. The projected first-query phase improved while full navigation and warm operations regressed. Even opening a client before IndexedDB access nearly tripled in median time. Shared load and different code both changed. The measurements cannot isolate either contribution. The revised write path also hashes data and rechecks old values. Chromium reported 1,409,024 then 1,376,256 bytes of storage use with persistence false. The initial client opens were 197.9 and 558.0 ms, worker installations 1,395.6 and 3,713.6 ms. The loopback server refused all requests during the cached samples. It counted zero in the baseline run and nine in the revision run. No asset bytes came from the server during that interval. The script did not retain those request paths. Each run ended by altering one physical title, which reproduced the substitution defect and verified its rejection after the change.

The Effect probe used 20 batches of 100 calls after one discarded warmup batch. Median batch times were 0.18 ms for a successful empty Effect, 31.86 ms for decoding a small list packet and 81.29 ms for decoding with platform and no-log layers and a deadline. The scoped sample ranged from 23.68 to 444.82 ms per batch. These are Node wall times using `Effect.runPromiseExit` on each call. They exclude Wasm, browser and storage work. The noise makes per-call attribution unreliable. The production runtime dependency in this package is Effect 4.2.1.

### M transfer and prepared data

These figures describe successive tested snapshots. The first browser revision used Rust core tree `20fe18c4d39d11e3e81e23ae3e4911185fccff7f`. The grouped snapshot, M repeats and final setup-recovery tests used the authority at `cf2c9bcdbacbec33b3fbaf43d0b825f259011683`, core tree `b0d70bbe81afb3ecc972e1db3ec04bbfe7cfa214`. That version answered the rare-term count in **one request**. Do not carry these count timings forward to a core returning a null count and continuation. The host must follow each `next` with unchanged filters until it receives an exact count. Measure the whole chain, including every intermediate request.

The seed 41 [corpus](../../crates/formola-core/examples/corpus.rs) used 10,000 issues, two changes per issue and 8,000 open at the end. The portable export retained 30,000 history entries. Recreate it in a disposable copy by stopping the example after the `create` loop, collecting `state.snapshot()?` by kind and writing `state.export_jsonl()?` once. Use a new output path. The input SHA-256 was `da33ed55e6ef6c065564146bc95118eabf84b35843721b3726a6f8468897de33` for 26,876,786 bytes. Import creates a new workspace and identity. It omits the native operation and event ledgers, so the stored footprint of this transfer cannot stand in for 30,000 local browser mutations.

Public `client.importWorkspace(bytes)` ran on a fresh profile with the actual transfer staged through Playwright on loopback. The baseline timed out after 60.31 seconds and the immediate catalog read also timed out. An intermediate integrity build timed out at 31.98 seconds. The first browser revision timed out at 48.63 seconds. Both revised catalog reads found zero committed entries. The 30-second deadline remained in force. Synchronous Wasm can yield control too late for the timer. Preserve uncertainty on lost acknowledgment.

To separate the costs, a direct Node call to the generated Wasm used 15.03 seconds of process CPU to import, 2.49 seconds to materialize the snapshot and 1.88 seconds to drain its 40,003 physical rows including record digests. Wasm linear memory reached 142,409,728 bytes and Node RSS 224,026,624 bytes. These observations cover neither IndexedDB nor the tab.

A separate prepared-data exercise bypassed the public import deadline only for **fixture setup**. In a disposable origin, the generated ABI imported the same bytes and materialized the complete snapshot. The fixture writer saved the resulting keys, payloads, digests and metadata in one strict IndexedDB transaction. Setup took 102.22 seconds including 38.37 seconds to decode and validate and another 8.19 seconds to prepare the snapshot. This cannot count as a successful public import. After setup, only the public client read and wrote the workspace. All three independent offline first-page reads, continuations, gets and rare-term counts succeeded. First queries took 14.81, 16.74 and 25.71 seconds under an explicit 30-second request limit. The first priority edit completed in 28.31 seconds and the next reload observed it. Two subsequent edits exceeded the deadline. Browser-reported usage was 31,971,338 bytes after the first commit.

The prepared profile's Chromium process tree reached 598.5 MiB proportional set size during the client exercise. The loaded empty document's median over the final 5.7 seconds before setup was 198.1 MiB. This observed difference exceeds the 200 MiB provisional M budget. The process tree includes caches, Wasm, worker and fixture setup remnants. It excludes the Node driver and separate test monitor. Sampling used psutil 7.2.2 and a 100 ms delay between process walks. The actual median interval was 484 ms, so peaks may be higher. Count changes across process restarts and the absence of an isolated control prevent reliable CPU, wakeup or energy conclusions.

### Grouped snapshot recheck

On the grouped revision, all four Rust ABI tests passed. The stock and Effect type checks, Biome, release Wasm build and Clippy passed. Both browser test files passed all ten cases in 66.35 seconds, including cursor continuity across an actual browser import and a later append. The new public import attempt on the integrated Rust validation path reached IndexedDB after 19.71 seconds. It queued 6,528 provisional adds before timing out at 30.21 seconds. The next list confirmed zero entries. The payload itself was within the configured limits.

Two more public attempts used the identical fixture served directly by the loopback harness with caching disabled. Each run started a fresh Chromium profile and measured after fetching the bytes. The first reached 10,240 provisional adds and timed out at 30.55 seconds. The registry remained empty. The second opened the client in 323.7 ms, started writes 9.63 seconds into import and committed all 10,472 rows in 17.83 seconds. The immediately checked catalog contained exactly one entry. Neither the deadline nor the transfer changed. CPU availability changed throughout these unpaired trials. One successful import cannot cancel the timeout findings.

The successful **public import** then completed three offline reloads, each with 8,000 open issues, two full 50-row pages and exactly 100 `rare41` matches. Each run verified the selected issue, a new priority edit, a matching local receipt and the resulting revision by rereading. Each later load saw the prior priority. The worker script alone reached the denying server three times. These tests used the documented 30-second request maximum. A routine five-second request could time out during cold hydration.

| Public M operation in ms | Trial 1 | Trial 2 | Trial 3 |
| --- | ---: | ---: | ---: |
| Cold first page | 6,104.0 | 9,390.8 | 8,457.1 |
| Next page | 37.7 | 156.0 | 303.0 |
| Get | 12.9 | 21.7 | 14.2 |
| Rare count | 167.5 | 311.9 | 186.5 |
| Edit through receipt | 10,906.2 | 14,968.0 | 10,256.0 |
| Reread through verification | 329.9 | 182.1 | 86.4 |

Under the same prepared-data procedure the grouped fixture occupied 10,472 records instead of 40,003. Payload size increased from 24,497,289 to 24,526,820 bytes with separators. Browser-reported origin use following the first edit fell from 31,971,338 to 13,222,786 bytes. The browser estimate can reflect compression and quota accounting, so use encoded bytes for enforcement. Fixture setup took 30.62 seconds including 15.14 seconds in Rust import, 2.57 seconds in snapshot generation and 12.92 seconds in storage and verification. The differing CPU load prevents attributing those elapsed-time changes solely to storage layout.

All three prepared-workspace offline loads returned the correct open count and full first and second pages. First queries took 6.24, 5.55 and 11.86 seconds. Priority edits completed in 14.22, 13.93 and 19.13 seconds. The second and third reloads observed the preceding edits. The loaded empty document's Chromium tree used a median 238.77 MiB before setup. The subsequent client exercise reached 504.84 MiB, a 266.07 MiB difference with a median 332 ms sample interval. The M targets for memory and latency remain unmet. The partial view still decodes every issue. Even with packed history, a cold mutation still requires a full validated snapshot.

The loopback server recorded exactly three denied requests for `/worker.js` during the grouped exercise. No other path was requested. A separate control observed no requests for three offline navigations and exactly three refused requests to the same script when the test explicitly called the browser's update method three times. The browser controls script update checks. Cached data operations remained successful while the server refused every request. This later instrumented run cannot identify the nine earlier requests individually.

### Headless download

The browser generator now selects `opt-level="s"` for the first-party Wasm crates only. No native profile, external tool, optimizer or runtime dependency was added. SHA-256 uses the existing Rust crate. The locked protocol digest still comes from the local v2 schema. The [builder](../../apps/web/tools/bindings.py) emits the exact Wasm integrity identifier and [packaging](../../apps/web/tools/package.py) hashes the public worker generation. Compare raw bytes and gzip bytes with the test document included. CSS and fonts were both zero.

| Asset | Baseline raw | Baseline gzip | Grouped snapshot raw | Grouped snapshot gzip |
| --- | ---: | ---: | ---: | ---: |
| Client module | 121,970 | 41,313 | 127,047 | 42,536 |
| Public worker | 58,700 | 20,858 | 58,700 | 20,852 |
| Wasm | 853,553 | 283,009 | 762,691 | 245,229 |
| Notices | 45,869 | 4,545 | 45,869 | 4,545 |
| Test document | 163 | 137 | 163 | 137 |
| Total | 1,080,255 | 349,862 | 994,470 | 313,299 |

After the public M runs the setup-recovery regression interrupted a real issue write and workspace creation separately, after commit. It checked receipt lookup for the former and a single catalog entry for the latter. Both type checkers, Biome and all ten tests passed again in the rebuilt client package, with 65.52 seconds for Vitest. The final setup-recovery change added 100 raw and 31 compressed client bytes. Its test package totaled 994,570 raw and 313,330 compressed bytes with the same Wasm. See the asset digests in the observations for each stage.

The headless subset is within the 512 KiB total, 180 KiB JavaScript and 280 KiB Wasm provisional budgets. Adding the actual shell, licensed fonts, styles and all required content could change the conclusion. A separate 390 × 844 run of the [small sample](../systems/browser-probe.md) with a path-counting server returned seven open issues on all 100 reloads of the first browser revision. It observed no denied requests. Median navigation was 1,487.44 ms and p95 was 2,552.40 ms. This is a desktop viewport check only.

## Repeat the browser diagnostics

Use a disposable checkout. The first browser revision can be reconstructed by applying the diffs for `d054bbc` and `0854595` in order on top of `f9e1451`. The resulting Git tree was compared to the tested tree. For the grouped run apply the recorded history paging change on top of `cf2c9bc`. The setup-recovery change came after that run. Hash each packaged file and compare the digest to the corresponding sample. The sample includes its actual asset set because the Rust authority also changed between builds.

Use the [offline probe](../systems/browser-probe.md) with an empty, 1280 × 800 context and a server that denies every request after worker takeover. For S, replace the initial sample creation with `client.create({ name: "Core" })`. Construct the following fields and operation IDs for each issue. Use the returned incarnation and the previous receipt revision for each update. Stage the payload before timing the public client call.

```js
for (let i = 1; i <= 100; i++) {
  const id = slot => "00000041-0000-4000-800" + slot + "-" + i.toString(16).padStart(12, "0")
  const label = j => "label-" + String((i + 41 + j) % 20).padStart(2, "0")
  const issue = id(0)
  const fields = {
    title: ("Synthetic issue 41/" + i).padEnd(64, "_"),
    body: "a".repeat(512), labels: [label(0)]
  }
  const created = await request("issue.create", { issue, incarnation, op: id(1), fields })
  const body = (i % 100 === 0 ? "needle41" : "content").padEnd(512, "_")
  const updated = await request("issue.update", {
    issue, incarnation, op: id(2), expected: created.revision, patch: { body }
  })
  await request("issue.update", {
    issue, incarnation, op: id(3), expected: updated.revision,
    patch: i % 5 === 0 ? { status: "done" } : { labels: [label(1)] }
  })
}
```

Here `request(method, params)` increments a decimal string request ID, encodes a local v2 request as UTF-8, awaits `client.request(workspace, bytes)`, checks success and returns `response.value.result`. Use the 100 warm pairs, export and 100 cached navigations described above. The probe records navigation time on the driver and subintervals separately using the browser's monotonic clock. In a disposable transaction change only the first issue's title bytes to the equal-length replacement, leave its digest untouched and issue a cold `issue.get`. Require `storage`. Never run corruption tests against user data.

For M, load the exact synthetic transfer into a byte array before timing. Use `performance.now()` immediately before and after `client.importWorkspace(bytes)`. Count provisional IDB adds by forwarding each invocation to the original `IDBObjectStore.prototype.add`. Verify the registry independently with `client.list()` even on timeout. Only after confirmed commit, register the worker, reload to establish control and repeat three times offline with a fresh client each time. Request 50 issues, check 8,000 open and follow the returned cursor for another 50. Read the first issue, run `issue.count` with `text` equal to `rare41` and `showDone` true, then set priority to urgent or high using the observed revision and a fresh op. Check the resulting receipt and reread before treating the edit as confirmed. Save all elapsed times and errors. Keep this public-path run distinct from the prepared-data diagnostic.

For the Effect comparison use the generated inputs from the same package. Run Node 24 in the browser package with type stripping. Loop over `Effect.succeed(undefined)`, `decode(bytes)` and `deadline(Effect.provide(decode(bytes), Layer.merge(platform, noLogs)), 5000)` using the boundary exports. Create the merged layer once. Encode `{"v":2,"id":"check","method":"issue.list","params":{"limit":50}}` once. Await 100 fresh `Effect.runPromiseExit` results in sequence per batch and assert every Exit succeeded. Repeat for 21 batches including the initial warmup.


### Public import and offline verification script

Save this independent JavaScript consumer as `m-public.mjs` outside the checkout. Use only the synthetic seed 41 export above. Its hash is checked before serving the fixture. From `apps/web` after `npm test` run `node /path/to/m-public.mjs /path/to/fixture-m.jsonl`. Standard output holds the JSON report. A missing operation, timeout or failed validation returns a nonzero status. This version adds continuation handling to the single-request count probe and has been syntax checked. Record a separate run against a paged authority before comparing costs.

```js
// Run from apps/web against the locally built test document.
import {createServer} from "node:http"
import {createRequire} from "node:module"
import {readFile} from "node:fs/promises"
import {createHash} from "node:crypto"
import {once} from "node:events"
import assert from "node:assert/strict"
const {chromium}=createRequire(process.cwd()+"/package.json")("playwright-core")
const types={"open":"text/html","client.js":"text/javascript","worker.js":"text/javascript",
 "formola_web_bg.wasm":"application/wasm","NOTICE.txt":"text/plain"}
const bytes=new Map(), assets={}
for(const name of Object.keys(types)){
 const b=await readFile("gen/test/"+name)
 bytes.set("/"+name,b)
 assets[name]=createHash("sha256").update(b).digest("hex")
}
let offline=false,misses=0,requests={}
const server=createServer((req,res)=>{
 if(offline){misses++;const k=bytes.has(req.url)?req.url:"other";requests[k]=(requests[k]??0)+1}
 const b=offline?undefined:bytes.get(req.url)
 res.writeHead(b?200:404,{"content-type":types[req.url.slice(1)]??"text/plain",
  "cache-control":"no-store","x-content-type-options":"nosniff","referrer-policy":"no-referrer"})
 res.end(b)
})
server.listen(0,"127.0.0.1")
await once(server,"listening")
const url="http://127.0.0.1:"+server.address().port+"/open"
const browser=await chromium.launch({executablePath:process.env.CHROMIUM_PATH??"/usr/bin/chromium"})
const results={version:browser.version(),assets,profiles:[]}
try {
 const ctx=await browser.newContext({viewport:{width:1280,height:800}})
 const page=await ctx.newPage()
 const fixture=await readFile(process.argv[2])
 results.fixture={size:fixture.length,sha256:createHash("sha256").update(fixture).digest("hex")}
 assert.equal(results.fixture.sha256,"da33ed55e6ef6c065564146bc95118eabf84b35843721b3726a6f8468897de33")
 types["fixture.jsonl"]="application/octet-stream"
 bytes.set("/fixture.jsonl",fixture)
 await page.goto(url)
 results.import=await page.evaluate(async()=>{
    const start=performance.now()
    const open=await window.adapter.openClient()
    if(!open.ok)throw Error("open")
    window.client=open.value
    const ready=performance.now()-start
    const bytes=new Uint8Array(await (await fetch('/fixture.jsonl',{cache:'no-store'})).arrayBuffer())
    const t=performance.now()
    const f=IDBObjectStore.prototype.add
    let writes=0,startWrites=0
    IDBObjectStore.prototype.add=function(...args) {
        if(!writes++) startWrites=performance.now()-t
        return f.apply(this,args)
    }
    const restored=await window.client.importWorkspace(bytes)
    const dt=performance.now()-t
    const catalog=await window.client.list()
    return {ready,startWrites,writes,elapsed:dt,restored:restored.ok?true:restored.error,entries:catalog.ok?catalog.value.items.length:catalog.error}
 })
 console.error("import",results.import)
 if(results.import.restored===true){
   await page.evaluate(async()=>{
      window.client.close()
      await navigator.serviceWorker.register("/worker.js",{type:"module",updateViaCache:"none"})
      await navigator.serviceWorker.ready
   })
   await page.goto(url)
   assert(await page.evaluate(()=>!!navigator.serviceWorker.controller))
   offline=true
   await ctx.setOffline(true)
   results.samples=[]
   for(let i=0;i<3;i++){
    const t=performance.now()
    await page.goto(url)
    const sample=await page.evaluate(async()=>{
      let stage=performance.now()
      const open=await window.adapter.openClient()
      if(!open.ok)throw Error("open")
      const client=open.value
      const list=await client.list()
      if(!list.ok||list.value.items.length!==1)throw Error("list")
      const ws=list.value.items[0]
      const times={setup:performance.now()-stage}
      const req=async(id,method,params,timeoutMs=30000)=>{
        const t=performance.now()
        const result=await client.request(ws.workspace,new TextEncoder().encode(JSON.stringify({v:2,id,method,params,timeoutMs})))
        times[id]=[performance.now()-t,result.ok?'ok':result.error.code]
        return result.ok?result.value.result:undefined
      }
      const page=await req('first','issue.list',{limit:50})
      if(page){
        if(page.items.length!==50||page.counts.open!==8000)throw Error('mismatch')
        const item=page.items[0];times.before=item.priority
        const second=await req('next','issue.list',{limit:50,cursor:page.next})
        if(second&&second.items.length!==50)throw Error('continuation')
        const got=await req('get','issue.get',{issue:item.issue})
        if(got&&got.revision!==item.revision)throw Error("stale")
        const countStart=performance.now(),seen=new Set()
        let cursor, found, pages=0
        do {
          const params={text:"rare41",showDone:true}
          if(cursor!==undefined)params.cursor=cursor
          found=await req("count"+(++pages),"issue.count",params)
          if(!found)break
          cursor=found.next
          if(cursor==null)break
          if(found.counts!==null||typeof cursor!=="string"||!cursor||seen.has(cursor)||pages>=64)throw Error("count continuation")
          seen.add(cursor)
        }while(true)
        times.countMs=performance.now()-countStart
        times.countPages=pages
        if(found){
          times.rare=found.counts?.total
          if(times.rare!==100)throw Error("rare count")
        }
        const priority=item.priority==="urgent"?"high":"urgent",op=crypto.randomUUID()
        const receipt=await req('edit','issue.update',{issue:item.issue,op,incarnation:ws.incarnation,expected:item.revision,patch:{priority}})
        if(receipt){
          if(receipt.op!==op||receipt.durability!=="local")throw Error("receipt")
          const read=await req("verify","issue.get",{issue:item.issue})
          if(!read||read.priority!==priority||read.revision!==receipt.revision)throw Error("priority")
        }
        const usage=await client.storage()
        if(usage.ok)times.usage=usage.value.usage
      }
      client.close()
      return times
    })
    console.error("tested",sample)
    results.samples.push({...sample,total:performance.now()-t})
   }
   results.unserved=misses;results.unservedByPath=requests
 }
 console.log(JSON.stringify(results))
 if(!results.import.restored||results.import.restored!==true||results.import.entries!==1||
    results.samples?.length!==3||results.samples.some(s=>
      s.rare!==100||["first","next","get","edit","verify"].some(k=>s[k]?.[1]!=="ok")
    ))process.exitCode=1
}finally{
 await browser.close()
 server.close()
 server.closeAllConnections()
}
```
