import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { readFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { once } from "node:events";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
const require = createRequire(fileURLToPath(new URL("../../../apps/web/package.json", import.meta.url)));
const { chromium } = require("playwright-core");

const fixture = await readFile(process.argv[3]);
const fixtureDigest = createHash("sha256").update(fixture).digest("hex");
assert.equal(fixtureDigest, "e97f8470f0e3a8f2312296bbe2b5100c0eda370214e2744bc47160090ff74d7f");
assert(process.env.CHROMIUM_PATH, "Set CHROMIUM_PATH to the qualified browser executable");
const routes = {
  open: "text/html",
  "client.js": "text/javascript",
  "worker.js": "text/javascript",
  "formola_web_bg.wasm": "application/wasm",
  "NOTICE.txt": "text/plain",
  "M.jsonl": "application/octet-stream",
};
const path = process.argv[2];
const assets = Object.fromEntries(await Promise.all(Object.keys(routes).map(async name =>
  [name, name === "M.jsonl" ? fixture : await readFile(path + "/" + name)]
)));
const hashes = Object.fromEntries(Object.entries(assets).map(([name, bytes]) =>
  [name, createHash("sha256").update(bytes).digest("hex")]
));
const server = createServer((request, response) => {
  const name = request.url.slice(1);
  const asset = assets[name];
  response.writeHead(asset ? 200 : 404, { "content-type": routes[name] ?? "text/plain", "cache-control": "no-store" });
  response.end(asset);
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const url = "http://127.0.0.1:" + server.address().port + "/open";
const browserServer = process.env.FORMOLA_PROBE_PYTHON
  ? await chromium.launchServer({ executablePath: process.env.CHROMIUM_PATH })
  : null;
const browser = browserServer ? await chromium.connect(browserServer.wsEndpoint())
  : await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const sampler = browserServer ? spawn(process.env.FORMOLA_PROBE_PYTHON,
  [fileURLToPath(new URL("browser_memory.py", import.meta.url)), String(browserServer.process().pid)],
  { stdio: ["pipe", "pipe", "inherit"] }) : null;
let sampleLines = "";
sampler?.stdout.on("data", (chunk) => { sampleLines += chunk; });
const samplerDone = sampler ? once(sampler, "close") : null;
const phase = (name) => sampler?.stdin.write(name + "\n");
try {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  await page.addInitScript(() => {
    const wrap = (f) => async (...args) => {
      const output = await f(...args);
      window.testMemory = (output.instance ?? output).exports.memory;
      return output;
    };
    WebAssembly.instantiate = wrap(WebAssembly.instantiate);
    WebAssembly.instantiateStreaming = wrap(WebAssembly.instantiateStreaming);
  });
  await page.goto(url);
  if (sampler) {
    phase("empty");
    await new Promise(resolve => setTimeout(resolve, 1200));
    phase("import");
  }
  const compareRows = process.env.FORMOLA_PROBE_COMPARE_ROWS === "true";
  const setup = await page.evaluate(async (compareRows) => {
    const opened = await window.adapter.openClient();
    if (!opened.ok) throw Error(JSON.stringify(opened));
    const bytes = new Uint8Array(await (await fetch("M.jsonl")).arrayBuffer());
    const start = performance.now();
    const random = crypto.randomUUID;
    let next = 0;
    if (compareRows) {
      crypto.randomUUID = () => `03456789-${(++next).toString().padStart(4, "0")}-4000-8000-0123456789ab`;
    }
    const imported = await opened.value.importWorkspace(bytes).finally(() => {
      if (compareRows) crypto.randomUUID = random;
    });
    if (!imported.ok) throw Error(JSON.stringify(imported));
    const duration = performance.now() - start;
    const wasmBytes = window.testMemory?.buffer.byteLength;
    opened.value.close();
    await navigator.serviceWorker.register("/worker.js", { type: "module" });
    await navigator.serviceWorker.ready;
    return { ...imported.value, duration, wasmBytes };
  }, compareRows);
  const installed = compareRows ? await page.evaluate(async () => {
    const db = await new Promise((resolve, reject) => {
      const request = indexedDB.open("formola-local");
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    });
    try {
      return await new Promise((resolve, reject) => {
        const rows = [];
        const cursor = db.transaction("records").objectStore("records").openCursor();
        cursor.onerror = () => reject(cursor.error);
        cursor.onsuccess = () => {
          const entry = cursor.result;
          if (!entry) {
            resolve(rows);
            return;
          }
          const { data, digest } = entry.value;
          rows.push([entry.primaryKey, data.byteLength, Array.from(digest)]);
          entry.continue();
        };
      });
    } finally {
      db.close();
    }
  }) : null;
  const installedRows = installed ? {
    count: installed.length,
    digest: createHash("sha256").update(JSON.stringify(installed)).digest("hex"),
  } : undefined;
  await page.reload();
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
  await new Promise(resolve => {
    server.close(resolve);
    server.closeAllConnections();
  });
  phase("offline");
  const samples = [];
  const cycles = Number(process.argv[4] ?? 20);
  const target = "00000041-0000-4000-8000-000000000001";
  let expected;
  for (let i = 0; i < cycles; i++) {
    await page.reload();
    const sample = await page.evaluate(async ({ workspace, incarnation, target, expected, i, related }) => {
      const opened = await window.adapter.openClient();
      if (!opened.ok) throw Error(JSON.stringify(opened));
      const client = opened.value;
      const encoder = new TextEncoder();
      const times = {};
      const wasms = {};
      const scans = {};
      let getAll = 0;
      const getAllRows = IDBObjectStore.prototype.getAll;
      IDBObjectStore.prototype.getAll = function(...args) { getAll++; return getAllRows.apply(this, args); };
      const send = async (method, params, labelOverride) => {
        const before = getAll;
        const start = performance.now();
        const envelope = { v: 2, id: "probe", method, params, timeoutMs: 30000 };
        const reply = await client.request(workspace, encoder.encode(JSON.stringify(envelope)));
        const label = labelOverride ?? (params.text === "needle41" && method === "issue.list" ? "search"
          : params.cursor ? method + "Next" : method);
        times[label] = (times[label] ?? 0) + performance.now() - start;
        scans[label] = (scans[label] ?? 0) + getAll - before;
        wasms[label] = window.testMemory?.buffer.byteLength;
        if (!reply.ok) throw Error(JSON.stringify({ method, reply }));
        return reply.value.result;
      };
      const status = await send("workspace.status", {});
      const list = await send("issue.list", { limit: 50 });
      const next = await send("issue.list", { limit: 50, cursor: list.next });
      const detail = await send("issue.get", { issue: target });
      const match = await send("issue.list", { text: "needle41", sortBy: "key", groupBy: "none", showDone: true, limit: 1 });
      if (match.items.length !== 1 || match.items[0].issue !== "00000041-0000-4000-8000-000000000064") {
        throw Error("missing first distant match");
      }
      let scan = { next: null };
      for (let page = 0; page < 40; page++) {
        scan = await send("issue.count", { text: "needle41", showDone: true, ...(scan.next === null ? {} : { cursor: scan.next }) });
        if (!scan.next) break;
      }
      if (scan.counts?.total !== 100 || scan.next !== null) throw Error("rare count incomplete");
      if (expected !== undefined && detail.revision !== expected) throw Error("prior write missing");
      const op = crypto.randomUUID();
      const receipt = await send("issue.update", {
        issue: target, expected: detail.revision, incarnation, op,
        patch: { priority: i % 2 === 0 ? "urgent" : "high" },
      });
      const replay = await send("operation.get", { op, incarnation });
      if (receipt.op !== replay.op || receipt.revision !== replay.revision || receipt.durability !== "local") {
        throw Error("receipt mismatch");
      }
      const refreshed = await send("issue.list", { limit: 50 }, "refresh");
      if (refreshed.viewSequence !== receipt.sequence || refreshed.counts.open !== 8000) {
        throw Error("stale list after edit");
      }
      const feed = await send("changes.list", { cursor: status.changeCursor });
      if (feed.items.length !== 1 || feed.items[0].op !== op) throw Error("change tail mismatch");
      if (related) {
        const timeline = await send("issue.history", { issue: target });
        if (timeline.items.length !== 4 + i || timeline.items[0].op !== op) throw Error("issue history mismatch");
        const discussion = await send("comment.list", { issue: target });
        if (discussion.items.length !== 0) throw Error("unexpected discussion");
      }
      client.close();
      return { times, scans, wasmBytes: wasms, head: status.head, count: list.counts.open,
        page: list.items.length, next: next.items.length, revision: receipt.revision };
    }, { workspace: setup.workspace, incarnation: setup.incarnation, target, expected, i,
      related: process.env.FORMOLA_PROBE_RELATED === "true" });
    assert.equal(sample.count, 8000);
    assert.equal(sample.head, String(30_000 + i));
    assert.equal(sample.page, 50);
    assert.equal(sample.next, 50);
    expected = sample.revision;
    delete sample.revision;
    samples.push(sample);
  }
  sampler?.stdin.end("stop\n");
  if (samplerDone) assert.equal((await samplerDone)[0], 0);
  const memory = sampleLines.trim().split("\n").filter(Boolean).map(line => JSON.parse(line));
  console.log(JSON.stringify({ browser: browser.version(), assets: hashes,
    fixtureBytes: fixture.length, importMs: setup.duration, importWasmBytes: setup.wasmBytes, installedRows, samples, memory }, null, 2));
} finally {
  if (sampler && !sampler.stdin.writableEnded) sampler.stdin.end("stop\n");
  server.close();
  await browser.close();
  await browserServer?.close();
}
