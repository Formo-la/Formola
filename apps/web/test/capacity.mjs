// Run from apps/web against the locally built test document.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { open, readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { chromium } from "playwright-core";

const types = {
  open: "text/html",
  "client.js": "text/javascript",
  "worker.js": "text/javascript",
  "formola_web_bg.wasm": "application/wasm",
  "NOTICE.txt": "text/plain",
};
const bytes = new Map(),
  assets = {};
for (const name of Object.keys(types)) {
  const b = await readFile(`gen/test/${name}`);
  bytes.set(`/${name}`, b);
  assets[name] = createHash("sha256").update(b).digest("hex");
}
let offline = false,
  misses = 0,
  requests = {};
const server = createServer((req, res) => {
  if (offline) {
    misses++;
    const k = bytes.has(req.url) ? req.url : "other";
    requests[k] = (requests[k] ?? 0) + 1;
  }
  const b = offline ? undefined : bytes.get(req.url);
  res.writeHead(b ? 200 : 404, {
    "content-type": types[req.url.slice(1)] ?? "text/plain",
    "cache-control": "no-store",
    "x-content-type-options": "nosniff",
    "referrer-policy": "no-referrer",
  });
  res.end(b);
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const url = `http://127.0.0.1:${server.address().port}/open`;
const profile = process.env.CAPACITY_TEMP_PROFILE;
const launch = {
  timeout: 90000,
  executablePath: process.env.CHROMIUM_PATH ?? "/usr/bin/chromium",
};
const viewport = { width: 1280, height: 800 };
const browser = profile ? undefined : await chromium.launch(launch);
const persistent = () => chromium.launchPersistentContext(profile, { ...launch, viewport });
let ctx = browser ? await browser.newContext({ viewport }) : await persistent();
const size = Number(process.argv[3]);
assert([100, 10000, 100000].includes(size));
const staged = process.argv[4] === "archive";
const results = { size, staged, assets, persistent: !!profile, restarts: 0 };
try {
  let page = ctx.pages()[0] ?? (await ctx.newPage());
  const session = await ctx.newCDPSession(page);
  results.version = (await session.send("Browser.getVersion")).product;
  await session.detach();
  await page.goto(url);
  results.blankStart = Date.now();
  await new Promise((resolve) => setTimeout(resolve, 1800));
  results.blankEnd = Date.now();
  const digest = createHash("sha256");
  let length = 0;
  for await (const chunk of (await open(process.argv[2])).createReadStream()) {
    length += chunk.length;
    digest.update(chunk);
  }
  results.fixture = { size: length, sha256: digest.digest("hex") };
  if (size === 10000)
    assert.equal(
      results.fixture.sha256,
      "da33ed55e6ef6c065564146bc95118eabf84b35843721b3726a6f8468897de33",
    );
  if (!staged) {
    types["fixture.jsonl"] = "application/octet-stream";
    bytes.set("/fixture.jsonl", await readFile(process.argv[2]));
  }
  await page.goto(url);
  if (staged) {
    await page.evaluate(() => {
      const input = document.createElement("input");
      input.type = "file";
      input.hidden = true;
      document.body.append(input);
    });
    await page.locator("input").setInputFiles(process.argv[2]);
  }
  results.startImport = Date.now();
  results.import = await page.evaluate(async (staged) => {
    const start = performance.now();
    const open = await window.adapter.openClient();
    if (!open.ok) throw Error("open");
    window.client = open.value;
    const ready = performance.now() - start;
    const bytes = staged
      ? document.querySelector("input").files[0]
      : new Uint8Array(await (await fetch("/fixture.jsonl", { cache: "no-store" })).arrayBuffer());
    const t = performance.now();
    const f = IDBObjectStore.prototype.add;
    let writes = 0,
      startWrites = 0;
    IDBObjectStore.prototype.add = function (...args) {
      if (!writes++) startWrites = performance.now() - t;
      return f.apply(this, args);
    };
    const restored = staged
      ? await window.client.importArchive(bytes)
      : await window.client.importWorkspace(bytes);
    const dt = performance.now() - t;
    const catalog = await window.client.list();
    return {
      ready,
      startWrites,
      writes,
      elapsed: dt,
      restored: restored.ok ? true : restored.error,
      entries: catalog.ok ? catalog.value.items.length : catalog.error,
    };
  }, staged);
  console.error("import", results.import);
  if (results.import.restored === true) {
    await page.evaluate(async () => {
      window.client.close();
      await navigator.serviceWorker.register("/worker.js", {
        type: "module",
        updateViaCache: "none",
      });
      await navigator.serviceWorker.ready;
    });
    await page.goto(url);
    assert(await page.evaluate(() => !!navigator.serviceWorker.controller));
    results.endImport = Date.now();
    offline = true;
    const closed = once(server, "close");
    server.close();
    server.closeAllConnections();
    await closed;
    assert(!server.listening);
    results.originClosed = true;
    await ctx.setOffline(true);
    results.samples = [];
    for (let i = 0; i < 3; i++) {
      if (profile) {
        await ctx.close();
        ctx = await persistent();
        await ctx.setOffline(true);
        page = ctx.pages()[0] ?? (await ctx.newPage());
        results.restarts++;
      }
      const started = Date.now();
      const t = performance.now();
      await page.goto(url);
      const sample = await page.evaluate(
        async ({ extended, size, staged }) => {
          const stage = performance.now();
          const open = await window.adapter.openClient();
          if (!open.ok) throw Error("open");
          const client = open.value;
          const list = await client.list();
          if (!list.ok || list.value.items.length !== 1) throw Error("list");
          const ws = list.value.items[0];
          const times = { setup: performance.now() - stage };
          const req = async (id, method, params, timeoutMs = 30000) => {
            const t = performance.now();
            const result = await client.request(
              ws.workspace,
              new TextEncoder().encode(JSON.stringify({ v: 2, id, method, params, timeoutMs })),
            );
            times[id] = [performance.now() - t, result.ok ? "ok" : result.error.code];
            return result.ok ? result.value.result : undefined;
          };
          const page = await req("first", "issue.list", { limit: 50 });
          times.navigated = performance.now();
          if (page) {
            if (page.items.length !== 50 || page.counts.open !== (size * 4) / 5)
              throw Error("mismatch");
            const item = page.items[0];
            times.before = item.priority;
            let cursorBefore;
            if (staged) {
              const history = await req("history", "issue.history", { issue: item.issue });
              if (!history?.items?.length) throw Error("history");
              const projected = await window.adapter.editDraft(
                client,
                ws.workspace,
                new TextEncoder().encode(
                  JSON.stringify({
                    v: 1,
                    action: "history",
                    issue: item.issue,
                    incarnation: ws.incarnation,
                  }),
                ),
              );
              if (!projected.ok || projected.value.history.items[0].op !== history.items[0].op)
                throw Error("draft history");
              cursorBefore = (
                await req("hello", "hello", { workspace: ws.workspace, maxMinor: 0, require: [] })
              ).changeCursor;
            }
            const second = await req("next", "issue.list", { limit: 50, cursor: page.next });
            if (second && second.items.length !== Math.min(50, (size * 4) / 5 - 50))
              throw Error("continuation");
            const got = await req("get", "issue.get", { issue: item.issue });
            if (got && got.revision !== item.revision) throw Error("stale");
            const countStart = performance.now(),
              seen = new Set();
            let cursor,
              found,
              pages = 0;
            do {
              const params = { text: "rare41", showDone: true };
              if (cursor !== undefined) params.cursor = cursor;
              found = await req(`count${++pages}`, "issue.count", params);
              if (!found) break;
              cursor = found.next;
              if (cursor == null) break;
              if (
                found.counts !== null ||
                typeof cursor !== "string" ||
                !cursor ||
                seen.has(cursor) ||
                pages >= 1024
              )
                throw Error("count continuation");
              seen.add(cursor);
            } while (cursor != null);
            times.countMs = performance.now() - countStart;
            times.countPages = pages;
            if (found) {
              times.rare = found.counts?.total;
              if (times.rare !== size / 100) throw Error("rare count");
            }
            const priority = item.priority === "urgent" ? "high" : "urgent",
              op = crypto.randomUUID();
            const receipt = await req("edit", "issue.update", {
              issue: item.issue,
              op,
              incarnation: ws.incarnation,
              expected: item.revision,
              patch: { priority },
            });
            if (receipt) {
              if (receipt.op !== op || receipt.durability !== "local") throw Error("receipt");
              if (staged) {
                const changes = await req("tail", "changes.list", { cursor: cursorBefore });
                if (changes?.items.length !== 1 || changes.items[0].op !== op)
                  throw Error("history tail");
              }
              const read = await req("verify", "issue.get", { issue: item.issue });
              if (!read || read.priority !== priority || read.revision !== receipt.revision)
                throw Error("priority");
            }
            if (extended) {
              const latencies = [];
              let rev = receipt.revision;
              const one = async (method, params) => {
                const start = performance.now();
                const result = await client.request(
                  ws.workspace,
                  new TextEncoder().encode(
                    JSON.stringify({
                      v: 2,
                      id: crypto.randomUUID().replaceAll("-", ""),
                      method,
                      params,
                      timeoutMs: 30000,
                    }),
                  ),
                );
                if (!result.ok) throw Error(`${method}.${result.error.code}`);
                return [performance.now() - start, result.value.result];
              };
              for (let turn = 0; turn < 210; turn++) {
                const op = crypto.randomUUID();
                const value = turn % 2 === 0 ? "high" : "urgent";
                const [edit, ok] = await one("issue.update", {
                  op,
                  incarnation: ws.incarnation,
                  issue: item.issue,
                  expected: rev,
                  patch: { priority: value },
                });
                if (ok.op !== op || ok.durability !== "local" || !ok.revision)
                  throw Error("not committed");
                rev = ok.revision;
                const [get, got] = await one("issue.get", { issue: item.issue });
                if (got.revision !== rev || got.priority !== value) throw Error("read after write");
                const [list, shown] = await one("issue.list", { limit: 50 });
                if (
                  shown.items.length !== 50 ||
                  shown.counts.open !== (size * 4) / 5 ||
                  !shown.items.some(
                    (r) => r.issue === item.issue && r.revision === rev && r.priority === value,
                  )
                )
                  throw Error("list projection");
                latencies.push([edit, get, list]);
              }
              const compound = {
                query: {
                  where: {
                    all: [
                      { any: [{ status: ["todo", "review"] }, { priority: ["high", "urgent"] }] },
                      { not: { label: ["label4"] } },
                    ],
                  },
                  groupBy: "priority",
                  order: ["status", "-key"],
                },
              };
              times.compound = [];
              for (let turn = 0; turn < 210; turn++) {
                const [ms, result] = await one("issue.list", compound);
                if (
                  result.items.length !== 50 ||
                  result.counts.open !== (size * 3) / 4 ||
                  Object.values(result.counts.byPriority).reduce((a, b) => a + b, 0) !==
                    result.counts.total ||
                  result.items[0].issue !== item.issue
                )
                  throw Error("compound projection");
                times.compound.push(ms);
              }
              times.timingColumns = ["update", "get", "list"];
              times.repeats = latencies;
              const review = await client.copyPreview(ws.workspace, {
                issue: item.issue,
                expected: rev,
                viewSequence: String(BigInt(ws.head) + 211n),
                historyLimit: 100,
              });
              if (!review.ok || !review.value.historyTruncated) throw Error("copy cutoff");
              const step = await client.prepareUndo(
                ws.workspace,
                new TextEncoder().encode(
                  JSON.stringify({
                    incarnation: ws.incarnation,
                    items: [{ issue: item.issue, original: op, op: crypto.randomUUID() }],
                  }),
                ),
              );
              if (!step.ok || step.value.items[0].error !== "stale") throw Error("stale undo");
              times.checkedReviews = true;
            }
            const usage = await client.storage();
            if (usage.ok) {
              times.usage = usage.value.usage;
              times.persistent = usage.value.persistent;
            }
          }
          client.close();
          return times;
        },
        { extended: i === 2 && size === 10000, size, staged },
      );
      console.error("tested", sample.first, sample.edit, sample.countMs);
      results.samples.push({
        ...sample,
        started,
        finished: Date.now(),
        total: performance.now() - t,
      });
    }
    if (staged) {
      results.exportStart = Date.now();
      const file = process.argv[5] === "file";
      results.file = file;
      results.export = await page.evaluate(
        async ({ size, file }) => {
          const open = await window.adapter.openClient();
          if (!open.ok) throw Error(open.error.code);
          const client = open.value;
          const catalog = await client.list();
          if (!catalog.ok) throw Error(catalog.error.code);
          const ws = catalog.value.items[0];
          const t = performance.now();
          let blob;
          if (file) {
            const dir = await navigator.storage.getDirectory();
            const target = await dir.getFileHandle("archive.jsonl", { create: true });
            const out = await client.writeArchive(ws.workspace, target);
            if (!out.ok) throw Error(`file export ${out.error.code}`);
            blob = await target.getFile();
            if (blob.size !== out.value) throw Error("size");
          } else {
            const out = await client.exportArchive(ws.workspace);
            if (!out.ok) throw Error(`export ${out.error.code}`);
            blob = out.value;
          }
          const tail = (await blob.slice(-4096).text()).trimEnd().split("\n").at(-1);
          const { counts } = JSON.parse(tail);
          if (counts.history !== size * 3 + 3 + (size === 10000 ? 210 : 0) || counts.issue !== size)
            throw Error("records lost");
          const result = {
            size: blob.size,
            history: counts.history,
            issues: counts.issue,
            elapsed: performance.now() - t,
          };
          client.close();
          return result;
        },
        { size, file },
      );
    }
    results.unserved = misses;
    results.unservedByPath = requests;
  }
  console.log(JSON.stringify(results));
  if (
    !results.import.restored ||
    results.import.restored !== true ||
    results.import.entries !== 1 ||
    results.samples?.length !== 3 ||
    results.samples.some(
      (s) =>
        s.rare !== size / 100 ||
        ["first", "next", "get", "edit", "verify"].some((k) => s[k]?.[1] !== "ok"),
    )
  )
    process.exitCode = 1;
} finally {
  if (browser) await browser.close();
  else await ctx.close();
  if (server.listening) server.close();
  server.closeAllConnections();
}
