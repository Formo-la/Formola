# Browser systems adapter

The browser calls the same [Rust core](../../crates/formola-core) and
[local v2 protocol](../../contracts/local/v2) as the installed engine. This
package exports a headless, account-free client. It owns local persistence.
It has no rendering, sign-in, pairing, grant, publication or remote transport
entry point. The browser is a separate origin-scoped store.

## Build and verify

Use the repository's locked Rust toolchain with `wasm32-unknown-unknown`,
`wasm-bindgen-cli 0.2.130`, Python 3.11+, Node 24.22.3 and npm 11.19.1.
Use a current Linux Chromium at `/usr/bin/chromium` or set `CHROMIUM_PATH`.
Playwright Core does not install a browser.

```sh
# From the repository root
cargo test --locked -p formola-web
cd apps/web
npm ci --ignore-scripts --no-audit --no-fund
npm run build
npm run check:source
npm run test:built
```

These three steps share one generated module in a clean checkout. After any edits,
start again at build. Standalone `npm run check` and `npm test` refresh their own inputs.

`npm run bindings` resolves the actual locked Cargo output from its artifact
stream, invokes the version-matched generator and binds the protocol and Wasm
hashes. The generator selects size optimization for the three first-party
browser crates, leaving native and dependency profiles untouched. `npm run types` alone checks existing bindings. The full check adds
Biome, independent stock and Effect diagnostics, and two deliberately failing
controls. `npm test` packages a synthetic document, starts only a loopback server
and uses disposable Chromium profiles. It consumes the same vectors as the Rust
test and a [native JSON Lines export](../../crates/formola-store/fixtures/core-v2.jsonl).
Browser checks are in [test/browser.test.ts](test/browser.test.ts).

## Embedding

Load `dist/client.js` as an ES module with `dist/formola_web_bg.wasm` alongside
it, served as `application/wasm`. Keep the public origin isolated and HTTPS.
Use no third-party resources. Send `Referrer-Policy: no-referrer` and a restrictive
same-origin CSP with only the necessary Wasm permission. Serve `NOTICE.txt` with
the bundle. It contains notices from the Rust dependency closure used by this
build, plus Effect's license and third-party notices. The bindings under `gen`
are private implementation details. Types for the public exports are in
[src/client.ts](src/client.ts).

```js
import { openClient, schemaDigest } from "./client.js"

const opened = await openClient()
if (opened.ok) {
  const client = opened.value
  try {
    const created = await client.sample()
    if (created.ok) {
      const hello = new TextEncoder().encode(JSON.stringify({
        v: 2, id: "h", method: "hello",
        params: { workspace: created.value.workspace, maxMinor: 0, require: ["issue.list"] }
      }))
      const peer = await client.request(created.value.workspace, hello)
      if (!peer.ok || peer.value.result.schema.sha256 !== schemaDigest) throw Error("Incompatible")
      const packet = new TextEncoder().encode(JSON.stringify({
        v: 2, id: "first", method: "issue.list", params: { status: "open" }
      }))
      const page = await client.request(created.value.workspace, packet)
      // Consume page.value.result or page.error locally. Do not log packets.
    }
  } finally {
    client.close()
  }
}
```

- `list(after?)` pages the registry in opaque workspace order. `create({ name })`
  and `sample()` create isolated local workspaces. When setup or import
  returns `check_registry`, inspect all catalog pages before retrying.
  Setup has no operation ID for a receipt lookup. Use `hello` with that
  workspace, `maxMinor: 0` and the required method names before proceeding.
  The embedding client owns negotiation. Direct calls still validate every
  request and grant no additional rights. Compare the returned schema digest with `schemaDigest`. Only negotiated
  operations are available. Keep the supplied incarnation with the workspace.
- `request(workspace, bytes, signal?)` takes a complete v2 UTF-8 request.
  One command per client at once. Calls fail busy instead of queuing writes.
  Use one fresh operation UUID per intent. Never silently regenerate it.
  A write is confirmed only by a successful result containing the local
  receipt. On `unknown`, preserve the draft, use `operation.get` for the same
  operation and incarnation, and reconcile before another attempt. On stale,
  reread and compare. Keep both versions available to the person.
- `nextChange(signal)` waits for a single origin-wide refresh hint. It can
  overlap one active command. Resubscribe after a hint, use `changes.list` with
  the last confirmed cursor and refresh on foreground even if no hint arrived.
  A notice carries no identifiers or data and cannot certify a commit. No idle
  poll runs. Abort the signal to unsubscribe. `close()` aborts work and releases
  the cached Wasm handle. Never rely on unloading a page to finish a command.
- `storage()` returns persistence status and browser usage and quota estimates.
  After disclosure, `requestPersistence()` can return false. Either way the
  user or browser may remove all site data. Private sessions and eviction can
  lose work. A missing workspace needs restore. Never recreate under the old ID.
- `exportWorkspace(id)` returns a plaintext, portable JSON Lines v2 snapshot.
  Explicitly warn before saving it. `importWorkspace(bytes)` validates the
  entire transfer and creates a fresh workspace, identity, incarnation and
  allocation namespace. Imported tombstones receive a fresh grace period.
  Browser clocks cannot prove 30 continuous days across restarts. Expiry
  remains pending on that uncertainty. When storage is blocked, `preview(bytes, packet)`
  allows one read-only query and a new export without making a durable claim.
  The single-buffer transfer and materialized row set each have a 64 MiB
  ceiling. Protocol frames keep their 256 KiB limit. Use the archive calls
  for larger backups.
- For large files prefer `writeArchive(workspace, target, signal?)`. Supply
  an empty `FileSystemFileHandle`, selected and reviewed on this device.
  The host needs transactional writes with exclusive mode. An unavailable
  API, denied access, an existing nonempty target or a competing writer
  must leave the destination alone. Keep the original backup separate.
  Each write drains about 4 MiB plus one batch to the browser swap file.
  A resumed read checks the original generation, refuses a change as stale
  and aborts the pending file. Only the checked trailer permits close.
  On success the return value is the byte count. Inspect the destination
  after an unknown close outcome before retrying. The browser cannot guard
  changes by an external filesystem writer. The export is plaintext.
- `exportArchive(workspace)` returns a verified plaintext `Blob`. The browser
  may retain this entire object in memory. Use
  `importArchive(file)` with a user-selected `File` or immutable `Blob`.
  These are the same v2 lines as the native archive. The input and output
  each have a 1 GiB ceiling with 256 KiB lines. A workspace has separate
  upper bounds of 1 GiB of encoded records and two million physical rows.
  History positions count logical changes, including multiple changes in one
  page. Quota, the 64 MiB derived directory or the current browser may limit
  installation earlier. Keep the original on any error. Inspect the registry
  after a lost setup reply. A transfer never resumes sync membership.
- `compactIssues(workspace, signal?)` is explicit offline maintenance.
  It verifies the full generation and replaces the issue layout in one
  strict transaction, including verification of the prior seal, unchanged
  authority and final physical count. Use it to pack an older installation
  or reclaim superseded base copies after widespread edits. Preserve a
  backup and leave room for transactional staging. Concurrent work can
  wait. Reopen before retry after an unknown outcome. It keeps all history
  and receipts. It offers no secure erasure guarantee.
- `rebuildDirectory(workspace)` checks all authoritative records and
  reconstructs the projection. Replacement requires the exact prior root.
  It cannot repair a bad record or restore a missing generation. In those
  cases preserve local storage and restore a known-good backup separately.
- `parsePrivateLink(text)` accepts only the canonical opaque HTTPS link from
  UX-04. In the trusted landing document run `consumePrivateLink()` immediately
  before client initialization. Serve this bootstrap at the constant path
  with no redirects and `Referrer-Policy: no-referrer`. Bundle it into the
  initial trusted code, with no external resources or request logging.
  Failure to clear history stops startup. Keep its return value ephemeral.
  Use `resolvePrivateLink(client, text)` for that value or a pasted link.
  Missing and inaccessible destinations return `undefined`. Only the local
  Rust reader can resolve a record. No URL grants authority or starts pairing.
  History, clipboard managers and recipients can retain the identifiers.

## Device controls

Use `appearance()` to obtain `{generation,state,value}`. A missing value returns
`{v:1}` with a null generation. To replace or reset, pass the observed
generation with a sparse [appearance record](../../docs/genesis/design.md)
or `value:null`. The reset itself gets a new generation. Preserve newer data
on `incompatible`. For an invalid current record offer explicit reset only.
Keep unsaved session choices separate. Refresh on hints and focus.

Use [editDraft and commitDraft](../../docs/qualification/drafts.md) for private
local checkpoints. The receipt and draft checks share the transaction that
installs the new checkpoint. The call cannot promise delivery of text still
in a caller's memory. On an uncertain outcome reread, reconcile, and preserve
later input. Read this data separately before recovery from a damaged index.
An explicit `history` review can reconstruct witnessed typing groups after
discard. The local group archive retains identifiers rather than copied text.
Private checkpoints never enter a portable export.

After reopening, use `editDraft` with a v1 `read`. If a pending update
remains, pass `{action:"reconcile", incarnation, issue, generation, op}`
to `commitDraft(client, workspace, input)`. Use the returned generation and
the pending operation UUID. No request is sent. An absent receipt keeps
the intent. After explicit review, use `action:"retry"` with those same
identifiers to submit the stored intent. A stale identity requires a new
read. Neither caller text nor an alternate operation is accepted on retry.

`copyPreview(workspace,{issue,expected,viewSequence})` returns text and flags
for local review. A positive `historyLimit` up to 100 explicitly requests
the broader AI preview. No output is copied or transmitted automatically.
`prepareUndo(workspace,bytes)` consumes a UTF-8 object with `incarnation` and
one to 100 `items` each containing `issue`, the `original` operation UUID and
a fresh `op`. Review the returned per-item `command` or `error`. Submit only
chosen conditional commands under normal receipt handling. Recheck the
remaining selection when its head changes. Missing original witnesses prevent
reversal. On indexed stores the bridge loads the target, children, ancestry
and optional history for a copy. Undo first reads both operation pairs, then
fetches their verified predecessor events and any deletion scope. An older
workspace, an oversized read set or an ambiguous history cutoff can require
a full read. Keep the review on one transaction.

`removeSample(workspace,incarnation,head)` is a separate destructive action.
Require explicit selection of the still-labeled sample and confirmation
against the displayed decimal head. It refuses an ordinary workspace, a
converted sample, unsettled drafts or an obsolete confirmation. On ambiguous
completion inspect the registry. There is no undelete.

## Transaction boundary

One Effect scope owns each request. A client reuses one connection until
close, version change or failure. Rust classifies mutations. Queue IndexedDB
work synchronously in the active callback. Individual request success remains
provisional. Return receipts only on strict readwrite transaction completion.
Drop speculative state on abort. A connection may refuse a blocked upgrade.

The database opens at version 6 with `workspaces`, `records`, `directory`,
`drafts`, `preferences`, `pages` and `imports`. Version 4 added the last
two stores. Version 5 fences writers unaware of packed issues. Version 6 fences writers requiring a second digest table. The authority codec remains format 2. Earlier
origins remain readable. The first successful edit of an unindexed workspace
checks its snapshot in Rust and installs all records and projections in the
same transaction. Format 1 has no prior digests. Export before upgrading.
Close older tabs, which cannot reopen the newer database. Never clear site
data to work around an incompatible version.

Format 2 binds each encoded row to workspace, kind and key with SHA-256.
Imported issues share immutable base pages in ID order, capped at 128 rows
and 256 KiB of payload. Oversize rows remain individual. Later issue writes
replace individual records. An edit retains at most one superseded base
copy, charged to the same physical workspace limit. A tombstone remains a
logical record. Bounded imports also pack complete groups of at least 64.
The host reads the individual row first, resolves remaining IDs from base
pages and restores the original Rust plan order before verification.
Maintenance merges both sets in bounded ID intervals. It checks superseded
rows too. The registry tracks physical keys and encoded data bytes. An
ordinary transaction still checks physical cardinality in its snapshot.

A committed operation can share a physical record with its receipt.
Immutable history pages are keyed by final logical position. Earlier
64-entry pages remain valid. New groups stop at 256 entries or 256 KiB
including separators. Append operations remain independent. Changes reads
start with the first covering page and request bounded groups until the
logical window is covered. Digests, derived data, private checkpoints and
database overhead also consume quota.

A one-shot transfer must have a private, stable `Uint8Array` until the
call settles. The adapter rejects shared backing. Rust reads 64 KiB chunks.
The complete validated state still occupies linear memory on this path.

The explicit archive path uses the Web Locks API to serialize restore per
origin. Lack of this capability returns `unavailable`. It consumes 1 MiB
slices and writes verified rows to a fresh, unregistered workspace. An
interruption leaves a durable marker. The next restore checks that the
abandoned ID is absent from the registry before reclaiming its rows. One
final strict transaction checks the trailer, catalog identity, counts,
digests, key reservations, relationship graph and ordered history. It
publishes the registration and derived directory together. An export
reads a single immutable snapshot and compares its independently derived
root before releasing output. The optional archive and repair calls have
a 15-minute overall deadline and take an AbortSignal. Ordinary commands
retain the negotiated timeout. Reads and writes can queue during maintenance.

Rust derives 64 ordered shards containing sort and filter fields, negative
search masks, parent and comment references, deletion groups and up to 101
history positions per issue. The extra position distinguishes 100 entries
from a truncated result. A generation-bound digest covers the ordered
shard hashes. Format 2 origins with the prior flat directory stay readable
and convert inside their next successful write. A v5 addressed workspace
also verifies the old directory against all 64 image keys before dropping
the duplicate rows on a successful edit. New workspaces use the ordered
image keys themselves as the manifest. Each key binds workspace, shard
and SHA-256 digest. A cold reader checks every page and its address before using
the projection. The explicit client retains one authenticated-by-checksum
generation. A writer rechecks the complete manifest and image key set,
verifies any image it replaces and serializes only dirty buckets. All
changes share one transaction. A missing image or changed address fails a
warm write. Damage limited to the bytes of an unused image at its original
address is detected on retrieval, replacement, or cold open. The image is
disposable and is never used to resurrect a missing authoritative record.

Rust maintains exact ID membership, status and facet totals, human keys,
discussion owners, children and deletion groups. Key and recency order are
constructed on demand and maintained across edits. The private draft history
reader checks the current issue and checkpoint in the same transaction,
follows recent absolute offsets and loads operation witnesses. A group
that spans older history causes a bounded reverse read. This does not
discard or coalesce actual operation rows.

Rust plans a single packet and reduces verified primary rows. The host loads
local identity, people, a checked history tail and up to 64 selected keys
per transport group. The issue sequence must match the sealed index even
when a prior issue at the same key has a valid digest. This check also covers
discarded text candidates, complete and unplanned indexed fallbacks.
Text counts release checked rows between groups. A cold
continuation can need its full prefix. Plans include ancestors, children or
full deletion membership as appropriate. Unbounded dependency closures over
1,024 keys can span many checked groups. A calendar change can
require an ordered scan for an assignment witness.
A partial engine cannot export or serve another packet. Exports always reload
and check authoritative rows independently of the secondary directory.

These checks catch accidental changes on the rows read. Cached or partial
queries cannot attest to unseen rows. The sequence witness applies to
issues and does not provide an independent version for every record type.
If index verification closes the connection during draft recovery, the host
obtains the current connection after the checked identity lookup. A failed
lookup cannot authorize a draft read. The checks cannot prevent rollback
or malicious rewrites by a same-origin script. On suspect data stop writes
and restore from a known-good export into a fresh workspace. Wasm executes
synchronously in the calling JavaScript realm. Timers cannot preempt a
running Wasm call. The adapter checks the deadline around the callback turn
and treats a missing acknowledgment conservatively. Use a dedicated module
worker for expensive work when integrating the visual host. Verify actual
responsiveness with the visual host on each target device.

## Offline lifecycle

The build emits a public-asset worker. To include an audited, self-contained
host document, run `python3 tools/package.py --document PATH --out DIRECTORY`
after building. Serve the resulting file `open` as HTML at the same relative
route. Register `./worker.js` as a module with `updateViaCache: "none"`.
The first successful load must be online. Wait for the service worker to
be ready before advertising cached return. The test fixture is not an app.

The worker installs only the exact public document when supplied, client,
Wasm and notices with per-file SHA-256 integrity, omitted credentials and no
redirects. No dynamic URL, query string or workspace data enters its cache.
A failed update cannot replace an active worker. Normal activation waits for
prior clients and then removes obsolete generations. A missing cached asset
fails closed. Restore the matching public assets online on a clean worker
update. Never clear IndexedDB as a cache repair. Browser-delivered code still
depends on trust in its serving origin. Signed delivery, actual production
headers, device keys, Safari, phones, visual behavior and enrollment remain
separate gates.

## Offline capacity consumer

Build the synthetic document with `npm test`. Generate the fixed seed
with `cargo run --locked --release -p formola-core --example corpus -- 10000 archive > /tmp/formola-m.jsonl`
from the repository root in a disposable environment.
From `apps/web` run `python3 tools/capacity.py /tmp/formola-m.jsonl 10000 --archive --profile`
with the same Python environment as the test lanes and local Chromium.
Use 100 or 100000 at both steps for S or L. The wrapper runs Chromium in
a temporary directory and restarts the browser for three offline returns.
The server is closed for all three. The caller captures one JSON object on
stdout. Keep stderr and the exit code. Without `--profile`, all navigations
share a disposable nonpersistent browser context. Omit `--archive` only
for the legacy small-buffer consumer. The host records process-tree PSS
and RSS, plus a paired blank baseline. The profile's IndexedDB bytes
include obsolete files still present after closing Chromium. Treat these
as observations of this build, with separate checks for OS durability,
browser eviction, transport and rendering.

## Verify cost without a release claim

After building the bindings, run `python3 tools/measure.py` on Linux with
the repository lane's psutil dependency. The probe copies the source and
generated type inputs into a temporary directory. It reuses the installed
dependency root, measures the stock compiler twice, the Effect checker, two
independent JS builds, one private deadline edit and one public signature
edit with its consumer. It runs no other package and removes the temporary
edits on exit. The 100 ms process-tree RSS samples count shared pages more
than once and can miss transient peaks. `npm test` runs the integrated
build separately and prints decoded and gzip sizes for each public file.
Only the pinned test kit's instability notice is a suggestion in test files.
Retain all four diagnostic errors in both compiler configurations.

See [host qualification](../../docs/qualification/hosts.md) for the subsequent
changes, adverse probes, reproducibility limits and updated measurements.

Directional observations on 2026-12-18 used Linux x86_64, four shared vCPUs,
16 GiB cgroup memory, Chromium 156.0.8078.79 and a disposable profile.
The isolated npm install took approximately 113 s and occupied 613 MiB
including development tools. The production dependency tree contained
only Effect 4.2.1. Stripping the initial Wasm's names and producer metadata
reduced 980,317 raw bytes to 805,748 and gzip from 282,993 to 266,160.
The build now uses both official generator switches, remaps repository and
registry paths and prints the actual sizes after every build.

The measured build with the reviewed native transfer fixture
(`07b5a015…`) produced the following headless bytes. The JS column budget
applies to both modules together. There were 134 lock entries including
platform alternatives. No optional route or web font shipped.

| File | Raw bytes | gzip bytes |
| --- | ---: | ---: |
| Client module | 121,970 | 41,314 |
| Asset worker | 58,619 | 20,810 |
| Wasm | 853,993 | 282,382 |
| Notices | 45,869 | 4,545 |
| Total | 1,080,451 | 349,051 |

A loopback profile at 1280 × 800 used the test document and storage without
persistence. The document was loaded before timing `openClient()` with
`performance.now()`. Wasm fetch and initialization took 644 ms. Creating
the eight-issue sample took 695 ms. Listing the seven open issues with
limit 50 took 217 ms. After the worker was ready the server denied asset
requests and Chromium was set offline. Reload through the first list
response, including client creation and workspace discovery, took 1,550 ms.
No public asset request reached the server in that interval. Twenty
identical reads on the warm client had a 71.65 ms median. Chromium's
`Performance.getMetrics` reported 3,724,360 bytes of JS heap used after
closing the client. This excludes native browser storage, Wasm memory
and the full tab and worker cost.

The TypeScript probe used the existing generated bindings. All checks passed,
including the two negative controls. The fixture edits existed only in a
disposable copy. Memory is sampled aggregate process-tree RSS.

| Operation | Seconds | Peak MiB |
| --- | ---: | ---: |
| Strict TypeScript | 8.836 | 180.6 |
| Strict repeat | 9.937 | 177.6 |
| Effect diagnostics | 20.404 | 188.8 |
| Bundle to fresh output | 4.845 | 107.7 |
| Identical bundle | 4.323 | 108.8 |
| Private edit bundle | 3.185 | 108.2 |
| Public edit with consumer, strict | 6.708 | 176.2 |
| Public edit bundle | 2.805 | 103.6 |

The eight Effect and real-browser tests took 91.36 s with one test worker.
The integrated test command took 847.98 s including a Cargo lock wait and
a release rebuild. These overlapped other work, so this cannot serve as a
clean-build baseline. The immediately repeated integrated package took
23.298 s including a 0.99 s Cargo no-op. The client and Wasm digests matched
the tested assets on repeat. Profile generation and shared-runner scheduling
before setting any ceiling. Combined diagnostics exceeded 12 s.

The cached probe exceeded the proposed 600 ms target. Keep the channel
unqualified. The build and browser shared a busy VM with other compilation
jobs, so repeat on the designated idle references before attribution.
The baseline is a single shared-host measurement. Full initial route costs
still require the production document, visual assets and responsive host.
Retain the separate [budget and reference methodology](../../docs/genesis/budgets.md)
for idle and active browser deltas, cold profiles, warm launches, interaction
latency, supported devices and release approval.
