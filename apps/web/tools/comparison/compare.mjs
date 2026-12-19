// Run only from apps/web, on a verified synthetic corpus and disposable profile.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { open, readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join } from "node:path";
import { gzipSync } from "node:zlib";
import { chromium } from "playwright-core";

const [input, n, kind, dist] = process.argv.slice(2),
  size = Number(n),
  sql = kind === "sqlite";
const hash = (b) => createHash("sha256").update(b).digest("hex");
const digest = createHash("sha256");
for await (const chunk of (await open(input)).createReadStream()) digest.update(chunk);
const fixture = digest.digest("hex");
assert.equal(
  fixture,
  {
    100: "7f89bb9041f0aad23cb3b4c76415e29fdb4a0bc0be1d538c8d734a65d3dda397",
    10000: "da33ed55e6ef6c065564146bc95118eabf84b35843721b3726a6f8468897de33",
    100000: "11bc00d1de08dc05d2568ec2ebd896abeba8b8b01e206ce6eaa5c0479bbc4e3a",
  }[n],
);
assert(process.env.CAPACITY_TEMP_PROFILE && ["sqlite", "idb"].includes(kind));
const start = performance.now();
const files = new Map([
  [
    "open",
    Buffer.from(
      '<!doctype html><meta name="referrer" content="no-referrer"><input type="file" hidden>',
    ),
  ],
]);
const collect = async (path, names) => {
  for (const name of names) files.set(name, await readFile(join(path, name)));
};
await collect("tools/comparison", ["client.mjs"]);
await collect("gen", ["formola_web_bg.wasm", "NOTICE.txt", sql ? "formola_web.js" : "client.js"]);
if (sql) {
  await collect("tools/comparison", ["sqlite.mjs"]);
  await collect(dist, [
    "index.mjs",
    "sqlite3-bundler-friendly-CKJF5XEn.mjs",
    "sqlite3-worker1-promiser.mjs",
    "sqlite3.wasm",
    "LICENSE.md",
  ]);
  const wasm = files.get("sqlite3.wasm");
  assert.equal(hash(wasm), "179b9ead9276152427a51ff88a9e670fb35a13ff432713f9fdf0a4788ecdb3b5");
  const migration = async (i) =>
    readFile("../../crates/formola-store/migrations/00" + i + ".sql", "utf8");
  const one = await migration(1),
    three = await migration(3);
  const schema =
    three.slice(three.indexOf("CREATE TABLE metadata"), three.indexOf("INSERT INTO metadata")) +
    one.slice(one.indexOf("CREATE TABLE records"), one.indexOf("CREATE TABLE issues")) +
    "CREATE TABLE pages(slot INTEGER PRIMARY KEY,hash BLOB NOT NULL,data BLOB NOT NULL) STRICT;" +
    "CREATE TABLE catalog(id INTEGER PRIMARY KEY,json TEXT NOT NULL) STRICT; PRAGMA user_version=1;";
  files.set("schema.sql", Buffer.from(schema));
}
const manifest = [...files].map(([url, b]) => ({
  url,
  integrity: "sha256-" + createHash("sha256").update(b).digest("base64"),
}));
const assets = JSON.stringify(manifest);
files.set(
  "worker.js",
  Buffer.concat([
    Buffer.from("const cacheName='" + hash(assets) + "',assets=" + assets + ";\n"),
    await readFile("gen/worker.js"),
  ]),
);
const result = {
  kind,
  size,
  fixture,
  prepareMs: performance.now() - start,
  files: {},
  restarts: 0,
  samples: [],
};
for (const [name, b] of files)
  result.files[name] = { raw: b.length, gzip: gzipSync(b, { level: 9 }).length, sha: hash(b) };
const server = createServer((req, res) => {
  const data = files.get(req.url.slice(1));
  const type =
    {
      ".js": "text/javascript",
      ".mjs": "text/javascript",
      ".wasm": "application/wasm",
      "": "text/html",
    }[extname(req.url)] ?? "text/plain";
  res.writeHead(data ? 200 : 404, { "content-type": type, "cache-control": "no-store" });
  res.end(data);
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const url = "http://127.0.0.1:" + server.address().port + "/open";
const launch = async () =>
  chromium.launchPersistentContext(process.env.CAPACITY_TEMP_PROFILE, {
    executablePath: process.env.CHROMIUM_PATH ?? "/usr/bin/chromium",
    viewport: { width: 1280, height: 800 },
  });
let ctx = await launch();
async function openPage(page) {
  page.on("pageerror", (e) => console.error(e.message.slice(0, 130)));
  const begin = performance.now();
  await page.goto(url);
  const data = await page.evaluate(async (kind) => {
    window.probe = await import("./client.mjs");
    window.test = await probe.open(kind);
    return {
      info: test.info,
      controlled: !!navigator.serviceWorker.controller,
      isolated: crossOriginIsolated,
      persistent: await navigator.storage.persisted(),
    };
  }, kind);
  return { ...data, elapsed: performance.now() - begin };
}
try {
  const page = ctx.pages()[0],
    session = await ctx.newCDPSession(page);
  result.version = (await session.send("Browser.getVersion")).product;
  await session.detach();
  await page.goto(url);
  result.blankStart = Date.now();
  await page.waitForTimeout(1800);
  result.blankEnd = Date.now();
  result.online = await openPage(page);
  await page.locator("input").setInputFiles(input);
  result.startImport = Date.now();
  await page.evaluate(async () => {
    await test.restore(document.querySelector("input").files[0]);
    if (!(await test.catalog())) throw Error("empty");
  });
  result.endImport = Date.now();
  console.error("import", kind, size, result.endImport - result.startImport);
  await page.evaluate(async () => {
    test.close();
    await navigator.serviceWorker.register("./worker.js", {
      type: "module",
      updateViaCache: "none",
    });
    await navigator.serviceWorker.ready;
  });
  const closed = once(server, "close");
  server.close();
  server.closeAllConnections();
  await closed;
  result.originClosed = true;
  const restart = async () => {
    await ctx.close();
    ctx = await launch();
    await ctx.setOffline(true);
    const p = ctx.pages()[0],
      boot = await openPage(p);
    assert(boot.controlled);
    result.restarts++;
    return [p, boot];
  };
  let expected = "none",
    state,
    p;
  for (let i = 0; i < 3; i++) {
    let boot;
    [p, boot] = await restart();
    const turns = i === 2 && size === 10000 ? 210 : 0;
    const sample = await p.evaluate(
      (args) => probe.exercise(test, ...args),
      [size, turns, expected],
    );
    const { issue, ws, rev, ...observed } = sample;
    assert(observed.navigationToFirst >= observed.first - 1);
    state = { issue, ws, rev };
    result.samples.push({ ...observed, boot, before: expected });
    expected = observed.priority;
    console.error("process", i, observed.first, observed.count, observed.firstEdit);
  }
  result.endInteraction = Date.now();
  if (sql) {
    result.db = await p.evaluate(() => test.stats());
    assert.equal(result.db.integrity, "ok");
  }
  result.dataBytes = await p.evaluate(async () => {
    async function sum(dir) {
      let bytes = 0;
      for await (const entry of dir.values())
        bytes += entry.kind === "file" ? (await entry.getFile()).size : await sum(entry);
      return bytes;
    }
    return sum(await navigator.storage.getDirectory());
  });
  result.usage = await p.evaluate(async () => (await navigator.storage.estimate()).usage);
  result.exportStart = Date.now();
  result.export = await p.evaluate(async () => {
    const dir = await navigator.storage.getDirectory();
    const file = await dir.getFileHandle("out.jsonl", { create: true });
    const info = await test.catalog();
    await test.export(info.workspace, file);
    const blob = await file.getFile();
    const { counts } = JSON.parse((await blob.slice(-4096).text()).trimEnd().split("\n").at(-1));
    return { bytes: blob.size, counts };
  });
  result.exportEnd = Date.now();
  assert.equal(result.export.counts.history, 3 * size + 3 + (size === 10000 ? 210 : 0));
  assert.equal(result.export.counts.issue, size);
  console.error("export", result.exportEnd - result.exportStart);
  if (size === 100) await failures();
  console.log(JSON.stringify(result));

  async function failures() {
    const { issue, ws, rev } = state;
    const packet = {
      v: 2,
      id: "write",
      method: "issue.update",
      params: {
        issue,
        expected: rev,
        incarnation: ws.incarnation,
        op: crypto.randomUUID(),
        patch: { priority: "medium" },
      },
    };
    const send = (page, packet, inject) =>
      page.evaluate(
        async ([packet, inject]) =>
          test.request(
            (await test.catalog()).workspace,
            new TextEncoder().encode(JSON.stringify(packet)),
            inject,
          ),
        [packet, inject],
      );
    const get = { v: 2, id: "read", method: "issue.get", params: { issue } };
    const receipt = {
      v: 2,
      id: "proof",
      method: "operation.get",
      params: { op: packet.params.op },
    };
    const verify = async (page) => {
      assert.equal((await send(page, get)).ok.result.revision, rev);
      assert.equal((await send(page, receipt)).error, "absent");
    };
    for (const mode of ["rollback", "full"]) {
      const failed = await send(p, packet, mode);
      assert(failed.error);
      if (mode === "full")
        assert(
          sql ? failed.code === 13 : failed.detail === "export_free_space",
          JSON.stringify(failed),
        );
      await verify(p);
      result[mode] = sql ? (failed.code ?? failed.error) : failed.detail;
    }
    if (sql) {
      const missing = await send(p, get, "missing");
      assert.equal(missing.error, "catalog mismatch");
      result.missing = missing.error;
      await verify(p);
      assert((await send(p, packet, "crash")).interrupted);
      await p.evaluate(() => test.close());
      [p] = await restart();
      await verify(p);
      result.termination = "no receipt";
    }
    const other = await ctx.newPage();
    const rival = structuredClone(packet);
    rival.params.op = crypto.randomUUID();
    if (sql) {
      await assert.rejects(openPage(other), /busy/);
      await other.close();
      assert((await send(p, packet)).ok);
      result.tabs = "busy";
    } else {
      await openPage(other);
      const replies = await Promise.all([send(p, packet), send(other, rival)]);
      assert.equal(replies.filter((r) => r.ok).length, 1);
      assert.equal(replies.filter((r) => r.error === "stale").length, 1);
      if (!replies[0].ok) {
        packet.params.op = rival.params.op;
        receipt.params.op = rival.params.op;
      }
      result.tabs = "one stale";
    }
    [p] = await restart();
    assert((await send(p, receipt)).ok);
    const committed = (await send(p, get)).ok.result;
    assert.equal(committed.priority, "medium");
    assert.equal((await send(p, packet)).ok.result.revision, committed.revision);
    assert.equal((await send(p, get)).ok.result.revision, committed.revision);
    result.replay = "same revision";
    if (sql) {
      const steps = await Promise.all(
        [1, 2, 3, 4].map((i) =>
          readFile("../../crates/formola-store/migrations/00" + i + ".sql", "utf8"),
        ),
      );
      result.migrations = await p.evaluate((steps) => test.migrations(steps), steps);
      assert.deepEqual(result.migrations.versions, [1, 2, 3, 4]);
      assert.equal(result.migrations.integrity, "ok");
      assert.equal(
        result.migrations.shape,
        "866aeeaeceb1ebc9bab742bbe1bed3b910ca947afa0b3a48da38c7f32e32a949",
      );
      assert(result.migrations.rejected && result.migrations.valid === 0);
    }
  }
} finally {
  await ctx.close();
  if (server.listening) server.close();
}
