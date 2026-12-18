import { readFile } from "node:fs/promises";
import { createServer, type Server } from "node:http";
import { expect, layer } from "@effect/vitest";
import * as Context from "effect/Context";
import * as Effect from "effect/Effect";
import * as Layer from "effect/Layer";
import { type Browser, chromium, type Page } from "playwright-core";
import type { Client, Result } from "../src/client";

declare global {
  interface Window {
    adapter: typeof import("../src/client");
    client: Client;
    backup: Uint8Array;
  }
}

const mime = new Map([
  ["open", "text/html"],
  ["worker.js", "text/javascript"],
  ["client.js", "text/javascript"],
  ["formola_web_bg.wasm", "application/wasm"],
  ["NOTICE.txt", "text/plain"],
]);
class Chromium extends Context.Service<Chromium, Browser>()("test/Chromium") {}
const engine = Layer.effect(
  Chromium,
  Effect.acquireRelease(
    Effect.promise(() =>
      chromium.launch({
        executablePath: process.env.CHROMIUM_PATH ?? "/usr/bin/chromium",
        timeout: 60_000,
      }),
    ),
    (handle) => Effect.promise(() => handle.close()),
  ),
);
const launch = Effect.gen(function* () {
  const files = new Map(
    yield* Effect.forEach(
      mime.keys(),
      (name) =>
        Effect.gen(function* () {
          const bytes = yield* Effect.promise(() => readFile(["gen/test", name].join("/")));
          return [name, bytes] as const;
        }),
      { concurrency: 2 },
    ),
  );
  const service = createServer((req, res) => {
    const key = req.url?.slice(1) ?? "";
    const content = files.get(key);
    res.setHeader("cache-control", "no-store");
    res.setHeader("x-content-type-options", "nosniff");
    res.setHeader("referrer-policy", "no-referrer");
    res.setHeader("content-type", mime.get(key) ?? "text/plain");
    res.statusCode = content ? 200 : 404;
    res.end(content);
  });
  const server = yield* Effect.acquireRelease(
    Effect.callback<Server>((resume) => {
      service.once("error", (reason) => resume(Effect.die(reason)));
      service.listen(0, "127.0.0.1", () => resume(Effect.succeed(service)));
    }),
    (server) =>
      Effect.sync(() => {
        server.close();
        server.closeAllConnections();
      }),
  );
  const address = server.address();
  if (!address || typeof address === "string") return yield* Effect.die("address");
  const origin = ["http://127.0.0.1", address.port].join(":");
  const browser = yield* Chromium;
  const context = yield* Effect.acquireRelease(
    Effect.promise(() => browser.newContext()),
    (handle) => Effect.promise(() => handle.close()),
  );
  const page = yield* Effect.promise(() => context.newPage());
  return { files, origin, context, page };
});

function unwrap<A>(value: Result<A>) {
  if (!value.ok) throw new Error(value.error.code);
  return value.value;
}
function visit(page: Page, origin: string) {
  return Effect.gen(function* () {
    yield* Effect.promise(() => page.goto(`${origin}/open`));
    const ok = yield* Effect.promise(() =>
      page.evaluate(async () => {
        const opened = await window.adapter.openClient();
        if (opened.ok) window.client = opened.value;
        return opened.ok;
      }),
    );
    expect(ok).toBe(true);
  });
}

function send(page: Page, workspace: string, packet: unknown) {
  const raw = typeof packet === "string" ? packet : JSON.stringify(packet);
  return Effect.promise(() =>
    page.evaluate(
      ({ workspace, raw }) => window.client.request(workspace, new TextEncoder().encode(raw)),
      { workspace, raw },
    ),
  );
}

const vectors = Effect.promise(() => readFile("../../contracts/local/v2/vectors.json", "utf-8"));
const createPayload = (incarnation: string) => ({
  v: 2,
  id: "A",
  method: "issue.create",
  params: {
    incarnation,
    op: crypto.randomUUID(),
    issue: crypto.randomUUID(),
    fields: { title: "Synthetic" },
  },
});

layer(engine, { timeout: 90_000, excludeTestServices: true })("Chromium", (it) => {
  it.effect("keeps private draft bytes across reload and refuses stale journal changes", () =>
    Effect.gen(function* () {
      const { page, origin, context } = yield* launch;
      yield* visit(page, origin);
      const peer = yield* Effect.promise(() => context.newPage());
      yield* visit(peer, origin);
      const key = [
        crypto.randomUUID(),
        crypto.randomUUID(),
        crypto.randomUUID(),
        crypto.randomUUID(),
      ] as const;
      const written = unwrap(
        yield* Effect.promise(() =>
          page.evaluate((key) => window.client.writeDraft(key, null, Uint8Array.of(1, 2, 3)), key),
        ),
      );
      expect(written).toBeTypeOf("string");
      yield* visit(page, origin);
      const reloaded = unwrap(
        yield* Effect.promise(() =>
          page.evaluate(async (key) => {
            const found = await window.client.readDraft(key);
            if (!found.ok) return found;
            if (!found.value) return { ok: true as const, value: null };
            return {
              ok: true as const,
              value: {
                revision: found.value.revision,
                bytes: Array.from(found.value.bytes),
              },
            };
          }, key),
        ),
      );
      expect(reloaded).toEqual({ revision: written, bytes: [1, 2, 3] });
      const race = yield* Effect.all(
        [
          Effect.promise(() =>
            page.evaluate(
              ({ key, written }) => window.client.writeDraft(key, written, Uint8Array.of(4)),
              { key, written },
            ),
          ),
          Effect.promise(() =>
            peer.evaluate(
              ({ key, written }) => window.client.writeDraft(key, written, Uint8Array.of(5)),
              { key, written },
            ),
          ),
        ],
        { concurrency: 2 },
      );
      expect(race.filter((result) => result.ok)).toHaveLength(1);
      expect(race.find((result) => !result.ok)).toMatchObject({ error: { code: "stale" } });
      const latest = unwrap(race.find((result) => result.ok) ?? race[0]);
      const discarded = unwrap(
        yield* Effect.promise(() =>
          peer.evaluate(({ key, latest }) => window.client.writeDraft(key, latest, null), {
            key,
            latest,
          }),
        ),
      );
      expect(discarded).toBeNull();
      const absent = unwrap(
        yield* Effect.promise(() => page.evaluate((key) => window.client.readDraft(key), key)),
      );
      expect(absent).toBeNull();
    }),
  );
  it.effect("checks comment dependencies and replays the receipt without scanning history", () =>
    Effect.gen(function* () {
      const { page, origin } = yield* launch;
      yield* visit(page, origin);
      const info = unwrap(
        yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Core" }))),
      );
      const { workspace, incarnation } = info;
      const caps = unwrap(
        yield* send(page, workspace, {
          v: 2,
          id: "hello",
          method: "hello",
          params: { workspace, maxMinor: 0, require: ["comment.create"] },
        }),
      );
      const created = createPayload(incarnation);
      const issue = unwrap(yield* send(page, workspace, created));
      yield* visit(page, origin);
      const packet = {
        v: 2,
        id: "comment",
        method: "comment.create",
        params: {
          issue: created.params.issue,
          expected: issue.result.revision,
          incarnation,
          op: crypto.randomUUID(),
          comment: crypto.randomUUID(),
          body: "Hi",
          mentions: [{ person: caps.result.person, start: 0, end: 2 }],
        },
      };
      const initialPage = unwrap(
        yield* send(page, workspace, {
          v: 2,
          id: "list",
          method: "issue.list",
          params: { limit: 50 },
        }),
      );
      const { first, retry, reads, after } = yield* Effect.promise(() =>
        page.evaluate(
          async ({ workspace, packet }) => {
            const getAll = IDBObjectStore.prototype.getAll;
            let reads = 0;
            IDBObjectStore.prototype.getAll = function (...args) {
              reads++;
              return getAll.apply(this, args);
            };
            const send = () =>
              window.client.request(workspace, new TextEncoder().encode(JSON.stringify(packet)));
            try {
              const first = await send();
              const retry = await send();
              const after = await window.client.request(
                workspace,
                new TextEncoder().encode(
                  JSON.stringify({ v: 2, id: "list", method: "issue.list", params: { limit: 50 } }),
                ),
              );
              return { first, retry, reads, after };
            } finally {
              IDBObjectStore.prototype.getAll = getAll;
            }
          },
          { workspace, packet },
        ),
      );
      expect(reads).toBe(0);
      expect(unwrap(first).result).toMatchObject({
        comment: packet.params.comment,
        durability: "local",
      });
      expect(retry).toEqual(first);
      expect(unwrap(after).result.viewSequence).toBe("2");
      expect(unwrap(after).result.counts).toEqual(initialPage.result.counts);
      const discussion = unwrap(
        yield* send(page, workspace, {
          v: 2,
          id: "discussion",
          method: "comment.list",
          params: { issue: created.params.issue },
        }),
      );
      expect(discussion.result.items).toEqual([
        expect.objectContaining({
          comment: packet.params.comment,
          body: "Hi",
          author: caps.result.person,
        }),
      ]);
      const history = unwrap(
        yield* send(page, workspace, {
          v: 2,
          id: "history",
          method: "issue.history",
          params: { issue: created.params.issue },
        }),
      );
      expect(history.result.items).toEqual([
        expect.objectContaining({ op: packet.params.op, kind: "comment" }),
        expect.objectContaining({ op: packet.params.op, kind: "issue" }),
        expect.objectContaining({ op: created.params.op, kind: "issue" }),
      ]);
      const cursorHistory = unwrap(
        yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, issue }) => {
              const proto = IDBObjectStore.prototype;
              const field = "getAllRecords";
              const original = Object.getOwnPropertyDescriptor(proto, field);
              Object.defineProperty(proto, field, { configurable: true, value: undefined });
              try {
                const packet = { v: 2, id: "history", method: "issue.history", params: { issue } };
                return await window.client.request(
                  workspace,
                  new TextEncoder().encode(JSON.stringify(packet)),
                );
              } finally {
                if (original) Object.defineProperty(proto, field, original);
                else Reflect.deleteProperty(proto, field);
              }
            },
            { workspace, issue: created.params.issue },
          ),
        ),
      );
      expect(cursorHistory).toEqual(history);
    }),
  );
  it.effect(
    "same Rust vectors, two tabs, restart, receipt recovery, export and private-link routing",
    () =>
      Effect.gen(function* () {
        const { origin, context, page } = yield* launch;
        const { valid, invalid } = JSON.parse(yield* vectors);
        yield* visit(page, origin);
        const created = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Core" }))),
        );
        const { workspace, incarnation } = created;
        expect(created).toMatchObject({ prefix: "COR", head: "0", sample: false });
        const second = yield* Effect.promise(() => context.newPage());
        yield* visit(second, origin);
        const hello = unwrap(
          yield* send(page, workspace, { ...valid[0], params: { ...valid[0].params, workspace } }),
        );
        expect(hello.result).toMatchObject({
          workspace,
          incarnation,
          major: 2,
          schema: {
            sha256: yield* Effect.promise(() => page.evaluate(() => window.adapter.schemaDigest)),
          },
        });
        for (const item of invalid) expect((yield* send(page, workspace, item)).ok).toBe(false);
        expect(
          yield* send(
            page,
            workspace,
            '{"v":2,"id":"a","id":"b","method":"issue.list","params":{}}',
          ),
        ).toMatchObject({ ok: false, error: { code: "invalid" } });
        const create = { ...valid[1], params: { ...valid[1].params, incarnation } };
        const ack = unwrap(yield* send(page, workspace, create));
        expect(ack).toMatchObject({
          ...valid[6],
          result: {
            ...valid[6].result,
            changed: expect.arrayContaining(valid[6].result.changed),
            revision: expect.any(String),
          },
        });
        expect(unwrap(yield* send(second, workspace, create))).toEqual(ack);
        expect(unwrap(yield* send(page, workspace, valid[2])).result).toMatchObject({
          items: [{ key: "COR-1", status: "todo" }],
        });
        const update = {
          ...valid[3],
          params: { ...valid[3].params, incarnation, expected: ack.result.revision },
        };
        const rival = {
          ...update,
          params: { ...update.params, op: crypto.randomUUID(), patch: { status: "progress" } },
        };
        const race = yield* Effect.all(
          [send(page, workspace, update), send(second, workspace, rival)],
          { concurrency: 2 },
        );
        const loser = race.find((value) => !value.ok);
        expect(loser).toEqual({ ok: false, error: valid[7].error });
        expect(race.filter((value) => value.ok)).toHaveLength(1);
        const winner = race[0].ok ? update : rival;
        const receipt = { ...valid[4], params: { op: winner.params.op } };
        const after = unwrap(yield* send(second, workspace, receipt));
        expect(after.result).toEqual(unwrap(yield* send(page, workspace, winner)).result);
        expect(
          yield* send(page, workspace, {
            ...winner,
            params: { ...winner.params, patch: { status: "todo" } },
          }),
        ).toMatchObject({
          ok: false,
          error: { code: "op_reused" },
        });
        yield* visit(second, origin);
        expect(unwrap(yield* send(second, workspace, receipt))).toEqual(after);
        const ids = { workspace, issue: create.params.issue };
        const links = yield* Effect.promise(() =>
          page.evaluate(({ workspace, issue }) => {
            const link = ["https://app.formo.la/open#", workspace, "/", issue].join("");
            return [link, `${link}?actor=me`, link.replace("app.", "user@app."), `${link}/`].map(
              window.adapter.parsePrivateLink,
            );
          }, ids),
        );
        expect(links).toEqual([ids, undefined, undefined, undefined]);

        const exported = yield* Effect.promise(() =>
          page.evaluate(async (workspace) => {
            const result = await window.client.exportWorkspace(workspace);
            if (result.ok) window.backup = result.value;
            return result.ok && result.value.length > 0;
          }, workspace),
        );
        expect(exported).toBe(true);
        const bad = yield* Effect.promise(() =>
          page.evaluate(() => window.client.importWorkspace(window.backup.slice(1))),
        );
        expect(bad.ok).toBe(false);
        const imported = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(() => window.client.importWorkspace(window.backup)),
          ),
        );
        expect(imported.workspace).not.toBe(workspace);
        expect(imported.prefix).toMatch(/^COR[A-F0-9]{12}$/);
        const status = { v: 2, id: "st", method: "workspace.status", params: {} };
        const complete = unwrap(yield* send(page, imported.workspace, status));
        const cold = unwrap(yield* send(second, imported.workspace, status));
        expect(cold.result.changeCursor).toEqual(complete.result.changeCursor);
        const fresh = unwrap(
          yield* send(page, imported.workspace, createPayload(imported.incarnation)),
        );
        const changes = unwrap(
          yield* send(second, imported.workspace, {
            v: 2,
            id: "ch",
            method: "changes.list",
            params: { cursor: cold.result.changeCursor },
          }),
        );
        expect(changes.result.items).toHaveLength(1);
        expect(fresh.result.key).toBe(`${imported.prefix}-1`);
        const loaded = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.list())),
        );
        expect(loaded.items).toHaveLength(2);
        const sample = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.sample())),
        );
        expect(sample.sample).toBe(true);
        expect((yield* send(second, sample.workspace, valid[2])).ok).toBe(true);

        const fixture = yield* Effect.promise(() =>
          readFile("../../crates/formola-store/fixtures/core-v2.jsonl", "utf-8"),
        );
        const native = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(
              (raw) => window.client.importWorkspace(new TextEncoder().encode(raw)),
              fixture,
            ),
          ),
        );
        const check = { v: 2, id: "count", method: "issue.count", params: { showDone: true } };
        const baseline = unwrap(yield* send(page, sample.workspace, check)).result.counts;
        expect(baseline).toMatchObject({ total: 8, open: 7 });
        expect(unwrap(yield* send(second, native.workspace, check)).result.counts).toEqual(
          baseline,
        );
        const denied = yield* Effect.promise(() =>
          page.evaluate(async (list) => {
            Object.defineProperty(globalThis, "indexedDB", {
              get: () => {
                throw new DOMException("", "SecurityError");
              },
            });
            const access = await window.client.list();
            const preview = await window.client.preview(
              window.backup,
              new TextEncoder().encode(JSON.stringify(list)),
            );
            return {
              access,
              readOnly:
                preview.ok && preview.value.mode === "read_only" && preview.value.output.length > 0,
            };
          }, valid[2]),
        );
        expect(denied).toMatchObject({
          access: { ok: false, error: { code: "unavailable" } },
          readOnly: true,
        });
      }),
    120_000,
  );

  it.effect(
    "real quota refusal leaves no partial workspace",
    () =>
      Effect.gen(function* () {
        const { origin, context, page } = yield* launch;
        yield* visit(page, origin);
        const session = yield* Effect.promise(() => context.newCDPSession(page));
        // Override before the first open. Chromium caches an initial allocation
        // for an active bucket, so a late override can still admit small writes.
        yield* Effect.promise(() =>
          session.send("Storage.overrideQuotaForOrigin", { origin, quotaSize: 1 }),
        );
        const full = yield* Effect.promise(() =>
          page.evaluate(() => window.client.create({ name: "No room" })),
        );
        yield* Effect.promise(() => session.send("Storage.overrideQuotaForOrigin", { origin }));
        expect(full).toMatchObject({ ok: false, error: { code: "storage", outcome: "unchanged" } });
        const catalog = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.list())),
        );
        expect(catalog.items).toEqual([]);
      }),
    120_000,
  );

  it.effect(
    "IDB puts are provisional, aborted work is dropped, lost replies reconcile, the origin can disappear",
    () =>
      Effect.gen(function* () {
        const { origin, page } = yield* launch;
        yield* visit(page, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Core" }))),
        );
        const create = createPayload(incarnation);

        // This fires after an actual individual request success. Durability still
        // depends on the transaction completion event.
        const crashed = yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, packet }) => {
              const real = IDBObjectStore.prototype.put;
              let observed = false;
              IDBObjectStore.prototype.put = function (data: unknown, key?: IDBValidKey) {
                const result = real.call(this, data, key);
                if (this.name === "workspaces")
                  result.addEventListener("success", () => {
                    observed = true;
                    this.transaction.abort();
                  });
                return result;
              };
              try {
                const response = await window.client.request(
                  workspace,
                  new TextEncoder().encode(JSON.stringify(packet)),
                );
                return { observed, response };
              } finally {
                IDBObjectStore.prototype.put = real;
              }
            },
            { workspace, packet: create },
          ),
        );
        expect(crashed).toMatchObject({
          observed: true,
          response: { ok: false, error: { code: "storage", outcome: "unchanged" } },
        });
        const receipt = {
          v: 2,
          id: "r",
          method: "operation.get",
          params: { op: create.params.op },
        };
        expect(yield* send(page, workspace, receipt)).toMatchObject({
          ok: false,
          error: { code: "absent" },
        });

        const denied = yield* Effect.promise(() =>
          page.evaluate(async () => {
            Object.defineProperty(navigator.storage, "persist", {
              value: () => Promise.resolve(false),
            });
            return window.client.requestPersistence();
          }),
        );
        expect(denied).toEqual({ ok: true, value: false });
        expect(
          unwrap(yield* Effect.promise(() => page.evaluate(() => window.client.storage()))).quota,
        ).toBeGreaterThan(0);

        yield* visit(page, origin);
        expect(yield* send(page, workspace, receipt)).toMatchObject({
          ok: false,
          error: { code: "absent" },
        });

        // Interrupt on the transaction complete event, after commit but before
        // receipt delivery. A repeat with the same operation ID must be harmless.
        const lost = yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, packet }) => {
              const real = IDBObjectStore.prototype.put;
              let controller = new AbortController();
              IDBObjectStore.prototype.put = function (data: unknown, key?: IDBValidKey) {
                if (this.name === "workspaces") {
                  const tx = this.transaction;
                  const complete = tx.oncomplete;
                  tx.oncomplete = (event) => {
                    controller.abort();
                    complete?.call(tx, event);
                  };
                }
                return real.call(this, data, key);
              };
              try {
                const result = await window.client.request(
                  workspace,
                  new TextEncoder().encode(JSON.stringify(packet)),
                  controller.signal,
                );
                controller = new AbortController();
                const setup = await window.client.create({ name: "Lost" }, controller.signal);
                return { result, setup };
              } finally {
                IDBObjectStore.prototype.put = real;
              }
            },
            { workspace, packet: create },
          ),
        );
        expect(lost.result).toMatchObject({
          ok: false,
          error: { code: "cancelled", outcome: "unknown", recovery: "check_receipt" },
        });
        expect(lost.setup).toMatchObject({
          ok: false,
          error: { code: "cancelled", outcome: "unknown", recovery: "check_registry" },
        });
        const catalog = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.list())),
        );
        expect(catalog.items.filter((item) => item.name === "Lost")).toHaveLength(1);
        const recovered = unwrap(yield* send(page, workspace, receipt));
        expect(recovered.result).toMatchObject({ key: "COR-1", durability: "local" });
        expect(unwrap(yield* send(page, workspace, create)).result).toEqual(recovered.result);
        // Simulate a torn origin restore while this tab retains a committed
        // projection. It must not regenerate a receipt from memory.
        const removed = yield* Effect.promise(() =>
          page.evaluate(
            ({ workspace, op }) =>
              new Promise<boolean>((resolve) => {
                const open = indexedDB.open("formola-local", 2);
                open.onerror = () => resolve(false);
                open.onsuccess = () => {
                  const db = open.result;
                  const tx = db.transaction("records", "readwrite");
                  tx.objectStore("records").delete([workspace, "receipt", op]);
                  tx.oncomplete = () => {
                    db.close();
                    resolve(true);
                  };
                  tx.onabort = () => {
                    db.close();
                    resolve(false);
                  };
                };
              }),
            { workspace, op: create.params.op },
          ),
        );
        expect(removed).toBe(true);
        expect(yield* send(page, workspace, create)).toMatchObject({
          ok: false,
          error: { code: "storage" },
        });
        const clear = () =>
          page.evaluate(
            () =>
              new Promise<boolean>((resolve) => {
                const deletion = indexedDB.deleteDatabase("formola-local");
                deletion.onsuccess = () => resolve(true);
                deletion.onblocked = deletion.onerror = () => resolve(false);
              }),
          );
        expect(yield* Effect.promise(clear)).toBe(true);
        expect(yield* send(page, workspace, receipt)).toMatchObject({
          ok: false,
          error: { code: "absent" },
        });
      }),
    120_000,
  );

  it.effect(
    "cached return works offline, a damaged update leaves the old generation, newer databases stay untouched",
    () =>
      Effect.gen(function* () {
        const { files, origin, context, page } = yield* launch;
        yield* Effect.promise(() => context.setOffline(true));
        const cold = yield* Effect.exit(Effect.tryPromise(() => page.goto(`${origin}/open`)));
        expect(cold._tag).toBe("Failure");
        yield* Effect.promise(() => context.setOffline(false));
        yield* visit(page, origin);
        const created = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Cache" }))),
        );
        yield* Effect.promise(() =>
          page.evaluate(async () => {
            await navigator.serviceWorker.register("/worker.js", {
              type: "module",
              updateViaCache: "none",
            });
            await navigator.serviceWorker.ready;
          }),
        );
        yield* visit(page, origin);
        const keys = yield* Effect.promise(() =>
          page.evaluate(async () => {
            const names = await caches.keys();
            const cache = await caches.open(names[0] ?? "missing");
            return (await cache.keys()).map((request) => new URL(request.url).pathname);
          }),
        );
        expect(keys.sort()).toEqual(["/NOTICE.txt", "/client.js", "/formola_web_bg.wasm", "/open"]);
        const worker = files.get("worker.js");
        if (!worker) return yield* Effect.die("worker missing");
        files.set(
          "worker.js",
          Buffer.from(worker.toString().replace('const cacheName="', 'const cacheName="next')),
        );
        files.set("formola_web_bg.wasm", Buffer.from("damaged update"));
        const failed = yield* Effect.promise(() =>
          page.evaluate(async () => {
            const registration = await navigator.serviceWorker.ready;
            await registration.update();
            const candidate = registration.installing;
            if (!candidate) return !registration.waiting;
            return new Promise<boolean>((resolve) => {
              candidate.onstatechange = () => {
                if (candidate.state === "redundant") resolve(true);
                if (candidate.state === "installed") resolve(false);
              };
            });
          }),
        );
        expect(failed).toBe(true);
        // Service worker updates can bypass a tab's network emulator.
        // Also remove all origin assets before exercising a cached return.
        files.clear();
        yield* Effect.promise(() => context.setOffline(true));
        yield* visit(page, origin);
        const result = unwrap(
          yield* send(page, created.workspace, createPayload(created.incarnation)),
        );
        expect(result.result.key).toBe("CAC-1");
        const second = yield* Effect.promise(() => context.newPage());
        yield* visit(second, origin);
        const changed = yield* Effect.promise(() =>
          second.evaluate(
            () =>
              new Promise<boolean>((resolve) => {
                const upgrade = indexedDB.open("formola-local", 3);
                upgrade.onblocked = upgrade.onerror = () => resolve(false);
                upgrade.onsuccess = () => {
                  upgrade.result.close();
                  resolve(true);
                };
              }),
          ),
        );
        expect(changed).toBe(true);
        expect(
          yield* Effect.promise(() => page.evaluate(() => window.client.list())),
        ).toMatchObject({
          ok: false,
          error: { code: "incompatible" },
        });
      }),
    120_000,
  );

  it.effect(
    "one cancellation cannot interrupt a second client during Wasm fetch",
    () =>
      Effect.gen(function* () {
        const { origin, page } = yield* launch;
        yield* Effect.promise(() => page.goto(`${origin}/open`));
        const observed = yield* Effect.promise(() =>
          page.evaluate(async () => {
            const original = window.fetch;
            const started = Promise.withResolvers<void>();
            const proceed = Promise.withResolvers<void>();
            let calls = 0;
            window.fetch = async (...args) => {
              calls++;
              started.resolve();
              await proceed.promise;
              return original(...args);
            };
            try {
              const cancel = new AbortController();
              const first = window.adapter.openClient(cancel.signal);
              await started.promise;
              const second = window.adapter.openClient();
              cancel.abort();
              const stopped = await first;
              proceed.resolve();
              const remaining = await second;
              if (remaining.ok) remaining.value.close();
              return { stopped, remaining: remaining.ok, calls };
            } finally {
              window.fetch = original;
            }
          }),
        );
        expect(observed).toMatchObject({
          stopped: { ok: false, error: { code: "cancelled" } },
          remaining: true,
          calls: 1,
        });
      }),
    120_000,
  );

  it.effect(
    "v1 upgrade preserves aborted edits and v2 checksums detect equal-length corruption",
    () =>
      Effect.gen(function* () {
        const { origin, page } = yield* launch;
        yield* visit(page, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Core" }))),
        );
        const create = createPayload(incarnation);
        const { issue } = create.params;
        const results = yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, issue, create }) => {
              const name = "formola-local";
              const request = <T>(pending: IDBRequest<T>) =>
                new Promise<T>((resolve, reject) => {
                  pending.onsuccess = () => resolve(pending.result);
                  pending.onerror = () => reject(new Error("IDB setup"));
                });
              const complete = (tx: IDBTransaction) =>
                new Promise<void>((resolve, reject) => {
                  tx.oncomplete = () => resolve();
                  tx.onabort = () => reject(new Error("IDB transaction"));
                });
              const send = (packet: unknown) =>
                window.client.request(workspace, new TextEncoder().encode(JSON.stringify(packet)));
              // Reproduce the previous physical store with real Rust records.
              const db = await request(indexedDB.open(name));
              const input = db.transaction(["records", "workspaces"]);
              const all = request(input.objectStore("records").getAll());
              const header = await request(input.objectStore("workspaces").get(workspace));
              const rows = await all;
              db.close();
              await request(indexedDB.deleteDatabase(name));
              const legacy = indexedDB.open(name, 1);
              legacy.onupgradeneeded = () => {
                legacy.result.createObjectStore("workspaces", { keyPath: "workspace" });
                legacy.result.createObjectStore("records", {
                  keyPath: ["workspace", "kind", "id"],
                });
              };
              const old = await request(legacy);
              const write = old.transaction(["records", "workspaces"], "readwrite");
              write.objectStore("workspaces").add({ ...header, format: 1 });
              for (const { workspace, kind, id, data } of rows)
                write.objectStore("records").add({ workspace, kind, id, data });
              await complete(write);
              const blocked = await window.client.list();
              old.close();
              const initial = await window.client.list();
              const add = IDBObjectStore.prototype.add;
              IDBObjectStore.prototype.add = function (data: unknown) {
                const result = add.call(this, data);
                IDBObjectStore.prototype.add = add;
                result.addEventListener("success", () => this.transaction.abort());
                return result;
              };
              const aborted = await send(create);
              IDBObjectStore.prototype.add = add;
              const unchanged = await window.client.list();
              const ack = await send(create);
              const downgrade = await request(indexedDB.open(name, 1)).then(
                () => true,
                () => false,
              );
              const upgraded = await request(indexedDB.open(name));
              const tx = upgraded.transaction(["records", "workspaces"], "readwrite");
              const checked = request(tx.objectStore("workspaces").get(workspace));
              const store = tx.objectStore("records");
              const key = [workspace, "issue", issue];
              const record = store.get(key);
              let edited = false;
              record.onsuccess = () => {
                const item = record.result;
                const text = new TextDecoder().decode(item.data);
                const replacement = text.replace("Synthetic", "Different");
                edited = replacement !== text && replacement.length === text.length;
                store.put({ ...item, data: new TextEncoder().encode(replacement) });
              };
              await complete(tx);
              upgraded.close();
              const exported = await window.client.exportWorkspace(workspace);
              const read = await send({ v: 2, id: "x", method: "issue.get", params: { issue } });
              return {
                blocked,
                initial,
                aborted,
                unchanged,
                ack,
                downgrade,
                format: (await checked).format,
                edited,
                exported,
                read,
              };
            },
            { workspace, issue, create },
          ),
        );
        expect(results).toMatchObject({
          blocked: { ok: false, error: { code: "busy" } },
          initial: { ok: true, value: { items: [{ head: "0" }] } },
          aborted: { ok: false, error: { code: "storage", outcome: "unchanged" } },
          unchanged: { ok: true, value: { items: [{ head: "0" }] } },
          ack: { ok: true, value: { result: { key: "COR-1", durability: "local" } } },
          downgrade: false,
          format: 2,
          edited: true,
          exported: { ok: false, error: { code: "storage" } },
          read: { ok: false, error: { code: "storage" } },
        });
      }),
    120_000,
  );

  it.effect(
    "one-shot hints, stalled writer deadline, paged storage hydration and clean teardown",
    () =>
      Effect.gen(function* () {
        const { origin, page } = yield* launch;
        yield* visit(page, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Batch" }))),
        );
        const stalled = yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, packet }) => {
              const db = await new Promise<IDBDatabase>((resolve, reject) => {
                const request = indexedDB.open("formola-local", 2);
                request.onerror = () => reject(new Error("open"));
                request.onsuccess = () => resolve(request.result);
              });
              const holder = db.transaction("workspaces", "readwrite");
              const store = holder.objectStore("workspaces");
              let running = true;
              const end = performance.now() + 2000;
              const pump = () => {
                if (running && performance.now() < end) store.get(workspace).onsuccess = pump;
              };
              pump();
              try {
                return await window.client.request(
                  workspace,
                  new TextEncoder().encode(JSON.stringify({ ...packet, timeoutMs: 10 })),
                );
              } finally {
                running = false;
                db.close();
              }
            },
            { workspace, packet: createPayload(incarnation) },
          ),
        );
        expect(stalled).toMatchObject({ ok: false, error: { code: "timeout" } });
        const first = yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, packet }) => {
              const controller = new AbortController();
              const hinted = window.client.nextChange(controller.signal);
              const result = await window.client.request(
                workspace,
                new TextEncoder().encode(JSON.stringify(packet)),
              );
              const timer = setTimeout(() => controller.abort(), 4000);
              try {
                return { result, hint: (await hinted).ok };
              } finally {
                clearTimeout(timer);
              }
            },
            { workspace, packet: createPayload(incarnation) },
          ),
        );
        expect(first).toMatchObject({
          hint: true,
          result: { ok: true, value: { result: { key: "BAT-1" } } },
        });
        yield* Effect.forEach(
          Array.from({ length: 39 }, () => createPayload(incarnation)),
          (packet, index) =>
            send(page, workspace, packet).pipe(
              Effect.map((response) => {
                expect(unwrap(response).result.key).toBe(["BAT", index + 2].join("-"));
                return response;
              }),
            ),
          { concurrency: 1, discard: true },
        );
        yield* visit(page, origin);
        const status = unwrap(
          yield* send(page, workspace, { v: 2, id: "s", method: "workspace.status", params: {} }),
        );
        expect(status.result.head).toBe("40");
        // Force full hydration after the cold read-only issue projection.
        const changes = unwrap(
          yield* send(page, workspace, { v: 2, id: "c", method: "changes.list", params: {} }),
        );
        expect(changes.result.items).toHaveLength(40);
        const closed = yield* Effect.promise(() =>
          page.evaluate(async () => {
            const active = window.client.nextChange(new AbortController().signal);
            window.client.close();
            return { active: await active, late: await window.client.list() };
          }),
        );
        expect(closed).toMatchObject({
          active: { ok: false, error: { code: "cancelled" } },
          late: { ok: false, error: { code: "cancelled" } },
        });
      }),
    120_000,
  );
});
