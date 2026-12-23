import { readFile } from "node:fs/promises";
import { createServer, type Server } from "node:http";
import { expect, layer } from "@effect/vitest";
import * as Context from "effect/Context";
import * as Effect from "effect/Effect";
import * as Layer from "effect/Layer";
import { type Browser, chromium, type Page } from "playwright-core";
import type { DeviceClient as Client, Result } from "../src/client";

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
  it.effect(
    "private landing requests omit identifiers and scrub fragments before local resolution",
    () =>
      Effect.gen(function* () {
        const { page, files } = yield* launch;
        const base = "https://app.formo.la/open";
        const input = [base, "#", crypto.randomUUID(), "/", crypto.randomUUID()].join("");
        const seen: string[] = [];
        yield* Effect.promise(async () => {
          // No request leaves this synthetic browser. Fail closed on any other asset.
          await page.route("**/*", async (route) => {
            const request = route.request();
            seen.push(request.url(), request.headers().referer ?? "");
            const name =
              request.url() === base
                ? "open"
                : request.url() === "https://app.formo.la/client.js"
                  ? "client.js"
                  : "";
            const body = files.get(name);
            if (!body) return route.abort();
            return route.fulfill({
              body,
              contentType: mime.get(name) ?? "text/plain",
              headers: { "referrer-policy": "no-referrer" },
            });
          });
          await page.goto(input);
        });
        const view = yield* Effect.promise(() =>
          page.evaluate(() => {
            const first = window.adapter.consumePrivateLink();
            const clean = location.href;
            history.replaceState(null, "", "/open#bad");
            const second = window.adapter.consumePrivateLink();
            return { first, clean, second, final: location.href };
          }),
        );
        expect(view).toEqual({ first: input, clean: base, second: undefined, final: base });
        expect(seen).toEqual([base, "", "https://app.formo.la/client.js", ""]);
      }),
    90000,
  );
  it.effect(
    "saved views survive restart and offline edits and stay out of private exports",
    () =>
      Effect.gen(function* () {
        const { page, origin, context } = yield* launch;
        yield* visit(page, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Views" }))),
        );
        const call = (method: string, params: object = {}) =>
          send(page, workspace, { v: 2, id: "request", method, params });
        for (const priority of ["low", "high", "urgent", "high"]) {
          const create = createPayload(incarnation);
          unwrap(
            yield* call("issue.create", {
              ...create.params,
              fields: { title: "Example", priority },
            }),
          );
        }
        const before = unwrap(yield* call("view.list")).result;
        const id = crypto.randomUUID();
        const query = {
          where: { not: { priority: ["low"] } },
          groupBy: "priority",
          order: ["-key"],
        };
        const definition = {
          name: "LocalOnly",
          query,
          presentation: { density: "compact", layout: "board", properties: ["key", "priority"] },
        };
        const put = {
          incarnation,
          id,
          scope: "personal",
          definition,
          op: crypto.randomUUID(),
          expected: before.personalRevision,
        };
        const saved = unwrap(yield* call("view.put", put));
        expect(saved.result.durability).toBe("local");
        const shared = {
          ...put,
          definition: { name: "Team", query },
          scope: "shared",
          op: crypto.randomUUID(),
          expected: before.sharedRevision,
        };
        unwrap(yield* call("view.put", shared));
        yield* visit(page, origin);
        yield* Effect.promise(() => context.setOffline(true));
        expect(unwrap(yield* call("view.put", put))).toEqual(saved);
        expect(unwrap(yield* call("view.list")).result).toMatchObject({
          personal: { [id]: definition },
          shared: { [id]: shared.definition },
        });
        const run = { query: `personal/${id}`, limit: 2 };
        expect(
          unwrap(yield* call("issue.list", { query: { where: { priority: ["medium", "high"] } } }))
            .result.prefill,
        ).toEqual([{ field: "priority", value: "high" }]);
        const first = unwrap(yield* call("issue.list", run)).result;
        expect(first).toMatchObject({
          counts: { total: 3, byPriority: { urgent: 1, high: 2, medium: 0, low: 0, none: 0 } },
          items: [{ key: "VIE-3" }, { key: "VIE-4" }],
        });
        expect(
          unwrap(yield* call("issue.list", { ...run, cursor: first.next })).result,
        ).toMatchObject({ items: [{ key: "VIE-2" }], counts: first.counts, next: null });
        expect(unwrap(yield* call("issue.count", { query: `shared/${id}` })).result.counts).toEqual(
          first.counts,
        );
        const edit = {
          ...put,
          op: crypto.randomUUID(),
          expected: saved.result.revision,
          definition: { ...definition, name: "PrivateEdit" },
        };
        const receipt = unwrap(yield* call("view.put", edit)).result;
        expect(yield* call("issue.list", { ...run, cursor: first.next })).toMatchObject({
          ok: false,
          error: { code: "cursor_reset" },
        });
        const backup = unwrap(
          yield* Effect.promise(() =>
            page.evaluate((ws) => window.client.exportWorkspace(ws), workspace),
          ),
        );
        const portable = new TextDecoder().decode(backup);
        expect(portable).toContain("Team");
        expect(portable).not.toContain("LocalOnly");
        expect(portable).not.toContain("PrivateEdit");
        unwrap(
          yield* call("view.put", {
            ...put,
            op: crypto.randomUUID(),
            expected: receipt.revision,
            definition: null,
          }),
        );
        expect(yield* call("issue.count", run)).toMatchObject({
          ok: false,
          error: { code: "absent" },
        });
      }),
    90000,
  );
  it.effect(
    "a person names and pictures themselves in this browser and keeps both",
    () =>
      Effect.gen(function* () {
        const { page, origin } = yield* launch;
        yield* visit(page, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Core" }))),
        );
        const people = send(page, workspace, {
          v: 2,
          id: "people",
          method: "people.list",
          params: {},
        }).pipe(Effect.map((reply) => unwrap(reply).result));
        const change = (row: Record<string, unknown>, patch: object) =>
          send(page, workspace, {
            v: 2,
            id: "profile",
            method: "person.update",
            params: {
              incarnation,
              op: crypto.randomUUID(),
              person: row.person,
              expected: row.revision,
              patch,
            },
          });
        const first = yield* people;
        const [me] = first.items as Record<string, unknown>[];
        const [, choice] = first.avatars as { avatar: string; color: string }[];
        if (!me || !choice) return yield* Effect.die("profile");
        expect(me).toMatchObject({ name: "Me", me: true, avatar: null, color: null });
        unwrap(yield* change(me, { name: "Ada Example", avatar: choice.avatar }));
        // What someone saw before their last change can't undo it.
        expect(yield* change(me, { name: "Me" })).toMatchObject({
          ok: false,
          error: { code: "stale" },
        });
        yield* visit(page, origin);
        const [kept] = (yield* people).items as Record<string, unknown>[];
        expect(kept).toMatchObject({ ...choice, name: "Ada Example", person: me.person });
        if (!kept) return yield* Effect.die("profile");
        // No picture ever comes from an address. One that only a newer app knows shows initials.
        expect(yield* change(kept, { avatar: "https://pictures.invalid/ada.png" })).toMatchObject({
          ok: false,
          error: { code: "invalid" },
        });
        unwrap(yield* change(kept, { avatar: crypto.randomUUID() }));
        expect((yield* people).items).toMatchObject([{ name: "Ada Example", color: null }]);
      }),
    90_000,
  );
  it.effect(
    "calendar changes use the first surviving witness even in Trash",
    () =>
      Effect.gen(function* () {
        const { page, origin } = yield* launch;
        yield* visit(page, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(() => window.client.create({ name: "Calendar" })),
          ),
        );
        const create = createPayload(incarnation);
        const { issue } = create.params;
        const row = unwrap(yield* send(page, workspace, create)).result;
        const edit = (method: string, expected: unknown, patch: object) =>
          send(page, workspace, {
            v: 2,
            id: "edit",
            method,
            params: { incarnation, op: crypto.randomUUID(), expected, ...patch },
          });
        const settings = send(page, workspace, {
          v: 2,
          id: "status",
          method: "workspace.settings",
          params: {},
        }).pipe(Effect.map((reply) => unwrap(reply).result));
        const calendar = (anchor: string) =>
          Effect.gen(function* () {
            const { revision } = yield* settings;
            return yield* edit("workspace.update", revision, {
              patch: { cycles: { enabled: true, anchor, length: 14 } },
            });
          });
        // The browser offers the same engine windows as native hosts, from its own clock.
        expect((yield* settings).cycleWindows).toEqual([]);
        unwrap(yield* calendar("2020-01-06"));
        const day = () => new Date().toISOString().slice(0, 10);
        const from = day();
        const windows = (yield* settings).cycleWindows as {
          cycle: number;
          start: string;
          end: string;
        }[];
        expect(windows).toHaveLength(6);
        expect(windows.some(({ start, end }) => start <= day() && from <= end)).toBe(true);
        expect(windows[0]?.cycle).toBeGreaterThan(150);
        unwrap(yield* calendar("2028-02-18"));
        const assigned = unwrap(
          yield* edit("issue.update", row.revision, { issue, patch: { cycle: 1 } }),
        ).result;
        const review = unwrap(
          yield* send(page, workspace, {
            v: 2,
            id: "review",
            method: "issue.deletePreview",
            params: { issue, action: "delete" },
          }),
        ).result;
        unwrap(
          yield* edit("issue.delete", assigned.revision, {
            issue,
            scopeDigest: review.scopeDigest,
            viewSequence: assigned.sequence,
          }),
        );
        yield* visit(page, origin);
        expect(yield* calendar("2028-02-19")).toMatchObject({
          ok: false,
          error: { code: "conflict" },
        });
      }),
    120_000,
  );

  it.effect(
    "packed issues and sparse replacements preserve plan order, export and repair",
    () =>
      Effect.gen(function* () {
        const { page, origin } = yield* launch;
        yield* visit(page, origin);
        const original = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(() => window.client.create({ name: "Interval" })),
          ),
        );
        const ids: string[] = [];
        // Cross the physical interval boundary. The final sparse edit is
        // deliberately after at least one base hit in its text-count group.
        for (let i = 0; i < 130; i++) {
          const create = createPayload(original.incarnation);
          ids.push(create.params.issue);
          unwrap(yield* send(page, original.workspace, create));
        }
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(async (id) => {
              const blob = await window.client.exportArchive(id);
              if (!blob.ok) throw Error("export");
              return window.client.importArchive(blob.value);
            }, original.workspace),
          ),
        );
        const issue = ids.sort()[1];
        const before = unwrap(
          yield* send(page, workspace, { v: 2, id: "get", method: "issue.get", params: { issue } }),
        ).result;
        const edited = unwrap(
          yield* send(page, workspace, {
            v: 2,
            id: "patch",
            method: "issue.update",
            params: {
              issue,
              incarnation,
              expected: before.revision,
              op: crypto.randomUUID(),
              patch: { priority: "urgent" },
            },
          }),
        ).result;
        // One sparse edit in 130 packed records. The first page must return
        // that current row first and avoid 49 negative point reads.
        const probe = yield* Effect.promise(() =>
          page.evaluate(async (ws) => {
            const proto = IDBObjectStore.prototype;
            const get = proto.get;
            let points = 0;
            let pointDone = false;
            let overlap = false;
            proto.get = function (key) {
              const request = get.call(this, key);
              if (this.name === "records" && Array.isArray(key) && key[1] === "issue") {
                points++;
                request.addEventListener("success", () => {
                  pointDone = true;
                });
              }
              if (this.name === "records" && key instanceof IDBKeyRange && key.lower[1] === "base")
                overlap ||= points > 0 && !pointDone;
              return request;
            };
            try {
              const params = { query: { groupBy: "priority", order: ["-key"] }, limit: 50 };
              const packet = JSON.stringify({ v: 2, id: "packed", method: "issue.list", params });
              const response = await window.client.request(ws, new TextEncoder().encode(packet));
              return { points, overlap, response };
            } finally {
              proto.get = get;
            }
          }, workspace),
        );
        expect(probe.points).toBe(1);
        expect(probe.overlap).toBe(true);
        const packed = unwrap(probe.response).result;
        expect(packed.items).toHaveLength(50);
        expect(Array.isArray(packed.items) && packed.items[0]).toMatchObject({
          issue,
          priority: "urgent",
        });
        const count = {
          v: 2,
          id: "text",
          method: "issue.count",
          params: { text: "Synthetic", showDone: true },
        };
        expect(unwrap(yield* send(page, workspace, count)).result.counts).toMatchObject({
          total: 130,
        });
        const outcome = yield* Effect.promise(() =>
          page.evaluate(async (id) => {
            const c = window.client;
            const dir = await navigator.storage.getDirectory();
            const dest = await dir.getFileHandle("interrupted.jsonl", { create: true });
            const controller = new AbortController();
            const saved = FileSystemWritableFileStream.prototype.write;
            let invoked = false;
            FileSystemWritableFileStream.prototype.write = async function (part) {
              await saved.call(this, part);
              invoked = true;
              controller.abort();
            };
            try {
              const stopped = await c.writeArchive(id, dest, controller.signal);
              if (stopped.ok || !invoked || (await dest.getFile()).size !== 0)
                throw Error("partial publication");
            } finally {
              FileSystemWritableFileStream.prototype.write = saved;
            }
            const copy = await c.exportWorkspace(id);
            const repaired = await c.rebuildDirectory(id);
            const originalAdd = IDBObjectStore.prototype.add;
            let replaced = 0;
            IDBObjectStore.prototype.add = function (value, key) {
              const req = originalAdd.call(this, value, key);
              if (this.name === "records" && value.kind === "base" && ++replaced === 2) {
                req.onsuccess = () => this.transaction.abort();
              }
              return req;
            };
            try {
              if ((await c.compactIssues(id)).ok || replaced !== 2) throw Error("interruption");
            } finally {
              IDBObjectStore.prototype.add = originalAdd;
            }
            const rolledBack = await c.exportWorkspace(id);
            if (
              !copy.ok ||
              !rolledBack.ok ||
              !copy.value.every((b, i) => rolledBack.value[i] === b) ||
              rolledBack.value.length !== copy.value.length
            )
              throw Error("torn repack");
            const compacted = await c.compactIssues(id);
            if (!compacted.ok || !repaired.ok || compacted.value.head !== repaired.value.head)
              throw Error("receipt boundary changed");
            const after = await c.exportArchive(id);
            if (!copy.ok || !repaired.ok || !after.ok) throw Error("rebuild");
            if (new TextDecoder().decode(copy.value) !== (await after.value.text()))
              throw Error("order");
            const old = indexedDB.open("formola-local", 4);
            return await new Promise<boolean>((resolve) => {
              old.onerror = () => resolve(old.error?.name === "VersionError");
              old.onsuccess = () => {
                old.result.close();
                resolve(false);
              };
            });
          }, workspace),
        );
        expect(outcome).toBe(true);
        yield* visit(page, origin);
        expect(unwrap(yield* send(page, workspace, count)).result.counts).toMatchObject({
          total: 130,
        });
        const check = unwrap(
          yield* send(page, workspace, { v: 2, id: "get", method: "issue.get", params: { issue } }),
        ).result;
        expect(check).toMatchObject({ revision: edited.revision, priority: "urgent" });
        const removed = yield* Effect.promise(() =>
          page.evaluate(async (id) => {
            const request = <T>(r: IDBRequest<T>) =>
              new Promise<T>((ok, no) => {
                r.onsuccess = () => ok(r.result);
                r.onerror = () => no(Error("request"));
              });
            const db = await request(indexedDB.open("formola-local"));
            try {
              const tx = db.transaction("records", "readwrite");
              const store = tx.objectStore("records");
              const range = IDBKeyRange.bound([id, "base"], [id, "base", []]);
              const keys = await request(store.getAllKeys(range));
              if (keys.length !== 2) return false;
              if (await request(store.count(IDBKeyRange.bound([id, "issue"], [id, "issue", []]))))
                return false;
              await request(store.delete(range));
              return true;
            } finally {
              db.close();
            }
          }, workspace),
        );
        expect(removed).toBe(true);
        expect(yield* send(page, workspace, count)).toMatchObject({
          ok: false,
          error: { code: "storage" },
        });
        expect(
          yield* Effect.promise(() =>
            page.evaluate((id) => window.client.exportArchive(id), workspace),
          ),
        ).toMatchObject({ ok: false, error: { code: "storage" } });
      }),
    120_000,
  );
  it.effect(
    "compaction resumes inside a base interval with more than 128 sparse issues",
    () =>
      Effect.gen(function* () {
        const { page, origin } = yield* launch;
        yield* visit(page, origin);
        const source = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.create({ name: "Dense" }))),
        );
        const add = (workspace: string, incarnation: string, n: number) => {
          const payload = createPayload(incarnation);
          payload.params.issue = `000000ee-0000-4000-8000-${n.toString(16).padStart(12, "0")}`;
          return send(page, workspace, payload);
        };
        for (const i of [1, 64, 132]) unwrap(yield* add(source.workspace, source.incarnation, i));
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(async (id) => {
              const archive = await window.client.exportArchive(id);
              if (!archive.ok) throw Error("archive");
              return window.client.importArchive(archive.value);
            }, source.workspace),
          ),
        );
        for (let i = 2; i < 132; i++) if (i !== 64) unwrap(yield* add(workspace, incarnation, i));
        const totals = {
          v: 2,
          id: "dense",
          method: "issue.count",
          params: { showDone: true, text: "Synthetic" },
        };
        expect(unwrap(yield* send(page, workspace, totals)).result.counts).toMatchObject({
          total: 132,
        });
        const equal = yield* Effect.promise(() =>
          page.evaluate(async (id) => {
            const c = window.client;
            const before = await c.exportArchive(id);
            const result = await c.compactIssues(id);
            const after = await c.exportArchive(id);
            return (
              result.ok &&
              before.ok &&
              after.ok &&
              (await before.value.text()) === (await after.value.text())
            );
          }, workspace),
        );
        expect(equal).toBe(true);
        yield* visit(page, origin);
        expect(unwrap(yield* send(page, workspace, totals)).result.counts).toMatchObject({
          total: 132,
        });
      }),
    120_000,
  );
  it.effect(
    "staged archive restores exact bytes, rejects a damaged tail, and repairs only reproducible directory images",
    () =>
      Effect.gen(function* () {
        const { origin, page } = yield* launch;
        yield* visit(page, origin);
        const outcome = yield* Effect.promise(() =>
          page.evaluate(async () => {
            const client = window.client;
            const sample = await client.sample();
            if (!sample.ok) throw new Error(sample.error.code);
            const id = sample.value.workspace;
            const raw = await client.exportWorkspace(id);
            const exportResult = await client.exportArchive(id);
            if (!raw.ok || !exportResult.ok)
              throw new Error(JSON.stringify([raw.ok, exportResult.ok || exportResult.error]));
            const data = exportResult.value;
            const equal = (await data.text()) === new TextDecoder().decode(raw.value);
            const dir = await navigator.storage.getDirectory();
            const dest = await dir.getFileHandle("export.jsonl", { create: true });
            const saved = await client.writeArchive(id, dest);
            if (
              !saved.ok ||
              saved.value !== data.size ||
              (await (await dest.getFile()).text()) !== (await data.text())
            )
              throw Error("changed staged bytes");
            if (
              (await client.writeArchive(id, dest)).ok ||
              (await (await dest.getFile()).text()) !== (await data.text())
            )
              throw Error("existing file replaced");
            const restored = await client.importArchive(data);
            if (!restored.ok) throw new Error(`restore ${restored.error.code}`);
            const malformed = await client.importArchive(data.slice(0, -1));
            const ws = restored.value.workspace;
            const verified = await client.exportWorkspace(ws);
            const streamed = await client.exportArchive(ws);
            const match =
              verified.ok &&
              streamed.ok &&
              (await streamed.value.text()) === new TextDecoder().decode(verified.value);
            const request = <T>(r: IDBRequest<T>) =>
              new Promise<T>((resolve, reject) => {
                r.onsuccess = () => resolve(r.result);
                r.onerror = () => reject(new Error("request"));
              });
            const db = await request(indexedDB.open("formola-local"));
            const records = db.transaction(["pages", "imports"]);
            const ids = request(
              records.objectStore("pages").getAllKeys(IDBKeyRange.bound([ws], [ws, []])),
            );
            const abandoned = await request(records.objectStore("imports").count());
            const key = (await ids)[0];
            if (!key) throw new Error("missing page");
            await request(
              db
                .transaction("pages", "readwrite")
                .objectStore("pages")
                .put(new Uint8Array([0]), key),
            );
            db.close();
            client.close();
            const reopened = await window.adapter.openClient();
            if (!reopened.ok) throw new Error(reopened.error.code);
            const c = reopened.value;
            const list = () =>
              c.request(
                ws,
                new TextEncoder().encode(
                  JSON.stringify({ v: 2, id: "check", method: "issue.list", params: {} }),
                ),
              );
            const damaged = await list();
            const backup = await c.exportArchive(ws);
            const fixed = await c.rebuildDirectory(ws);
            const result = await list();
            const catalog = await c.list();
            c.close();
            return {
              equal,
              match,
              malformed,
              abandoned,
              damaged,
              backup: backup.ok,
              fixed: fixed.ok,
              result: result.ok,
              items: catalog.ok && catalog.value.items.length,
            };
          }),
        );
        expect(outcome).toMatchObject({
          equal: true,
          match: true,
          malformed: { ok: false },
          abandoned: 0,
          damaged: { ok: false, error: { code: "storage" } },
          backup: true,
          fixed: true,
          result: true,
          items: 2,
        });
      }),
    120_000,
  );

  it.effect(
    "trusted previews, conditional Undo and sample removal preserve private edits",
    () =>
      Effect.gen(function* () {
        const { page, origin } = yield* launch;
        yield* visit(page, origin);
        const sample = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.sample())),
        );
        const { workspace, incarnation } = sample;
        const first = createPayload(incarnation);
        const issue = first.params.issue;
        const a = unwrap(yield* send(page, workspace, first));
        const op = crypto.randomUUID();
        const b = unwrap(
          yield* send(page, workspace, {
            v: 2,
            id: "b",
            method: "issue.update",
            params: {
              op,
              issue,
              incarnation,
              expected: a.result.revision,
              patch: { title: "Latest" },
            },
          }),
        );
        const results = yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, issue, incarnation, op, base, head }) => {
              if (typeof base !== "string" || typeof head !== "string")
                throw new Error("invalid receipt");
              const encode = (data: object) => new TextEncoder().encode(JSON.stringify(data));
              const client = window.client;
              const copy = await client.copyPreview(workspace, {
                issue,
                expected: base,
                viewSequence: head,
                historyLimit: 1,
              });
              const undo = await client.prepareUndo(
                workspace,
                encode({ incarnation, items: [{ issue, original: op, op: crypto.randomUUID() }] }),
              );
              const prefix = { v: 1, incarnation, issue };
              const draft = await window.adapter.editDraft(
                client,
                workspace,
                encode({
                  ...prefix,
                  action: "input",
                  over: "Latest",
                  generation: null,
                  text: "Original draft",
                  composing: false,
                  field: "title",
                  editedAt: "2000",
                  session: crypto.randomUUID(),
                }),
              );
              const stale = await client.removeSample(workspace, incarnation, "0");
              const refused = await client.removeSample(workspace, incarnation, head);
              if (!draft.ok) throw new Error(draft.error.code);
              const discard = await window.adapter.editDraft(
                client,
                workspace,
                encode({ ...prefix, action: "discard", generation: draft.value.generation }),
              );
              const removed = await client.removeSample(workspace, incarnation, head);
              const after = await client.list();
              const replay = await client.removeSample(workspace, incarnation, head);
              const other = await client.create({ name: "Ordinary" });
              if (!other.ok) throw new Error("create");
              const ordinary = await client.removeSample(
                other.value.workspace,
                other.value.incarnation,
                other.value.head,
              );
              return { copy, undo, stale, refused, discard, removed, after, replay, ordinary };
            },
            { workspace, issue, incarnation, op, base: b.result.revision, head: b.result.sequence },
          ),
        );
        expect(unwrap(results.copy).text).toContain("Latest");
        expect(unwrap(results.undo).items).toMatchObject([
          {
            original: op,
            issue,
            command: {
              method: "issue.update",
              params: { expected: b.result.revision, patch: { title: "Synthetic" } },
            },
          },
        ]);
        expect(results).toMatchObject({
          stale: { ok: false, error: { code: "stale" } },
          refused: { ok: false, error: { code: "conflict" } },
          discard: { ok: true },
          removed: { ok: true },
          after: { ok: true, value: { items: [] } },
          replay: { ok: false, error: { code: "absent" } },
          ordinary: { ok: false, error: { code: "denied" } },
        });
      }),
    120_000,
  );
  it.effect(
    "device choices reject stale and unknown writes and preserve future records",
    () =>
      Effect.gen(function* () {
        const { page, origin } = yield* launch;
        yield* visit(page, origin);
        const first = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.appearance())),
        );
        expect(first).toEqual({ state: "current", generation: null, value: { v: 1 } });
        const saved = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(() =>
              window.client.appearance({ generation: null, value: { v: 1, motion: "reduce" } }),
            ),
          ),
        );
        yield* visit(page, origin);
        expect(
          unwrap(yield* Effect.promise(() => page.evaluate(() => window.client.appearance()))),
        ).toEqual(saved);
        const steps = yield* Effect.promise(() =>
          page.evaluate(async (generation) => {
            const stale = await window.client.appearance({ generation: null, value: null });
            const reset = await window.client.appearance({ generation, value: null });
            const invalid = await window.client.appearance({
              generation,
              value: Object.assign({ v: 1 as const }, { other: true }),
            });
            const raw = await new Promise<IDBDatabase>((resolve, reject) => {
              const req = indexedDB.open("formola-local");
              req.onsuccess = () => resolve(req.result);
              req.onerror = () => reject(new Error("open"));
            });
            try {
              const replace = (value: object) =>
                new Promise<void>((resolve, reject) => {
                  const tx = raw.transaction("preferences", "readwrite");
                  tx.objectStore("preferences").put({ generation, value }, "appearance");
                  tx.oncomplete = () => resolve();
                  tx.onabort = () => reject(new Error("put"));
                });
              await replace({ v: 1, motion: "all" });
              const damaged = await window.client.appearance();
              const repaired = await window.client.appearance({ generation, value: null });
              await replace({ v: 2, motion: "all" });
              const future = await window.client.appearance();
              const refused = await window.client.appearance({ generation, value: null });
              const again = await window.client.appearance();
              const usable = await window.client.sample();
              return { stale, reset, invalid, damaged, repaired, future, refused, again, usable };
            } finally {
              raw.close();
            }
          }, saved.generation),
        );
        expect(steps).toMatchObject({
          stale: { ok: false, error: { code: "stale" } },
          reset: { ok: true, value: { state: "current", value: { v: 1 } } },
          invalid: { ok: false, error: { code: "invalid" } },
          damaged: { ok: true, value: { state: "invalid", value: { v: 1 } } },
          repaired: { ok: true, value: { state: "current" } },
          future: { ok: true, value: { state: "incompatible", value: { v: 1 } } },
          refused: { ok: false, error: { code: "incompatible" } },
          again: { ok: true, value: { state: "incompatible" } },
          usable: { ok: true },
        });
      }),
    120_000,
  );

  it.effect(
    "v2 workspace upgrades atomically, refuses a torn directory and retains a portable recovery path",
    () =>
      Effect.gen(function* () {
        const { page, origin } = yield* launch;
        yield* visit(page, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() => page.evaluate(() => window.client.sample())),
        );
        const first = createPayload(incarnation);
        const proof = unwrap(yield* send(page, workspace, first));
        const output = yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, first, second }) => {
              const request = <T>(r: IDBRequest<T>) =>
                new Promise<T>((resolve, reject) => {
                  r.onsuccess = () => resolve(r.result);
                  r.onerror = () => reject(new Error("request"));
                });
              const complete = (tx: IDBTransaction) =>
                new Promise<void>((resolve, reject) => {
                  tx.oncomplete = () => resolve();
                  tx.onabort = () => reject(new Error("transaction"));
                });
              const db = await request(indexedDB.open("formola-local"));
              const from = db.transaction(["workspaces", "records"]);
              const rows = request(from.objectStore("records").getAll());
              const h = await request(from.objectStore("workspaces").get(workspace));
              delete h.seal;
              delete h.addressed;
              db.close();
              await request(indexedDB.deleteDatabase("formola-local"));
              const legacy = indexedDB.open("formola-local", 2);
              legacy.onupgradeneeded = () => {
                legacy.result.createObjectStore("workspaces", { keyPath: "workspace" });
                legacy.result.createObjectStore("records", {
                  keyPath: ["workspace", "kind", "id"],
                });
              };
              const old = await request(legacy);
              const write = old.transaction(["workspaces", "records"], "readwrite");
              write.objectStore("workspaces").add(h);
              for (const r of await rows) write.objectStore("records").add(r);
              await complete(write);
              old.close();
              const send = (packet: unknown) =>
                window.client.request(workspace, new TextEncoder().encode(JSON.stringify(packet)));
              const retry = await send(first);
              let interrupted = false;
              const add = IDBObjectStore.prototype.add;
              IDBObjectStore.prototype.add = function (value: unknown, key?: IDBValidKey) {
                const result = add.call(this, value, key);
                if (this.name === "pages") {
                  IDBObjectStore.prototype.add = add;
                  result.addEventListener("success", () => {
                    interrupted = true;
                    this.transaction.abort();
                  });
                }
                return result;
              };
              const abort = await send(second);
              IDBObjectStore.prototype.add = add;
              if (!interrupted) throw new Error("missed upgrade interruption");
              const unchanged = await window.client.list();
              const commit = await send(second);
              if (!commit.ok) throw new Error("commit");
              const prefix = {
                v: 1,
                incarnation: second.params.incarnation,
                issue: second.params.issue,
              };
              const encode = (data: object) => new TextEncoder().encode(JSON.stringify(data));
              const checkpoint = await window.adapter.editDraft(
                window.client,
                workspace,
                encode({
                  ...prefix,
                  action: "input",
                  over: "Synthetic",
                  generation: null,
                  text: "Only in this draft",
                  composing: false,
                  field: "title",
                  editedAt: "2000",
                  session: crypto.randomUUID(),
                }),
              );
              if (!checkpoint.ok) throw new Error(checkpoint.error.code);
              const upgraded = await request(indexedDB.open("formola-local"));
              const corrupt = upgraded.transaction("pages", "readwrite");
              corrupt
                .objectStore("pages")
                .delete(IDBKeyRange.bound([workspace, "01"], [workspace, "01", []]));
              await complete(corrupt);
              upgraded.close();
              const opened = await window.adapter.openClient();
              if (!opened.ok) throw new Error("open");
              try {
                const torn = await opened.value.request(
                  workspace,
                  new TextEncoder().encode(JSON.stringify(second)),
                );
                const recovered = await window.adapter.editDraft(
                  opened.value,
                  workspace,
                  encode({ ...prefix, action: "read" }),
                );
                const exported = await opened.value.exportWorkspace(workspace);
                return {
                  retry,
                  abort,
                  unchanged,
                  commit,
                  torn,
                  recovered,
                  checkpoint,
                  exported: exported.ok,
                };
              } finally {
                opened.value.close();
              }
            },
            { workspace, first, second: createPayload(incarnation) },
          ),
        );
        expect(unwrap(output.retry)).toEqual(proof);
        expect(output.recovered).toEqual(output.checkpoint);
        expect(output).toMatchObject({
          abort: { ok: false, error: { code: "storage", outcome: "unchanged" } },
          unchanged: { ok: true, value: { items: [{ head: proof.result.sequence }] } },
          commit: { ok: true },
          torn: { ok: false, error: { code: "storage" } },
          exported: true,
        });
      }),
    120_000,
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
          views: {
            sha256: yield* Effect.promise(() => page.evaluate(() => window.adapter.viewsDigest)),
          },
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
        const resolved = yield* Effect.promise(() =>
          page.evaluate(async ({ workspace, issue }) => {
            const open = (w: string, i: string) =>
              window.adapter.resolvePrivateLink(
                window.client,
                `https://app.formo.la/open#${w}/${i}`,
              );
            return [
              await open(workspace, issue),
              await open(crypto.randomUUID(), issue),
              await open(workspace, crypto.randomUUID()),
            ];
          }, ids),
        );
        expect(resolved).toEqual([ids, undefined, undefined]);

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
                const open = indexedDB.open("formola-local", 6);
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
                const upgrade = indexedDB.open("formola-local", 7);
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
        const evicted = yield* Effect.promise(() =>
          page.evaluate(async () => {
            const name = (await caches.keys()).find((k) => k.startsWith("formola:assets:"));
            if (!name || !(await caches.delete(name))) throw Error("Missing active cache");
            const other = await caches.open("unrelated");
            await other.put("/NOTICE.txt", new Response("unrelated"));
            const response = await fetch("/NOTICE.txt");
            return { status: response.status, recreated: await caches.has(name) };
          }),
        );
        expect(evicted).toEqual({ status: 503, recreated: false });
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
    "a warm writer refuses damaged shard bytes and a prior valid issue with its original digest",
    () =>
      Effect.gen(function* () {
        const { origin, page } = yield* launch;
        yield* visit(page, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(() => window.client.create({ name: "Checks" })),
          ),
        );
        const create = createPayload(incarnation);
        const base = unwrap(yield* send(page, workspace, create)).result.revision;
        const results = yield* Effect.promise(() =>
          page.evaluate(
            async ({ workspace, create, base }) => {
              const request = <T>(r: IDBRequest<T>) =>
                new Promise<T>((resolve, reject) => {
                  r.onsuccess = () => resolve(r.result);
                  r.onerror = () => reject(new Error("request"));
                });
              const db = await request(indexedDB.open("formola-local"));
              const put = (store: string, row: unknown, key?: IDBValidKey) =>
                new Promise<void>((resolve, reject) => {
                  const tx = db.transaction(store, "readwrite");
                  tx.oncomplete = () => resolve();
                  tx.onabort = () => reject(new Error("put"));
                  tx.objectStore(store).put(row, key);
                });
              const send = (packet: object) =>
                window.client.request(workspace, new TextEncoder().encode(JSON.stringify(packet)));
              const { issue, incarnation } = create.params;
              const update = (expected: unknown, title: string) =>
                send({
                  v: 2,
                  method: "issue.update",
                  id: "edit",
                  params: {
                    incarnation,
                    issue,
                    expected,
                    patch: { title },
                    op: crypto.randomUUID(),
                  },
                });
              const key = [workspace, "issue", issue];
              const current = () =>
                request(db.transaction("records").objectStore("records").get(key));
              const old = await current();
              const proto = IDBObjectStore.prototype;
              const one = proto.get,
                many = proto.getAll;
              let reads = 0,
                issueReads = 0,
                pages = 0;
              proto.get = function (key) {
                if (this.name === "pages") reads++;
                if (
                  this.name === "records" &&
                  Array.isArray(key) &&
                  key[1] === "issue" &&
                  key[2] === issue
                )
                  issueReads++;
                return one.call(this, key);
              };
              proto.getAll = function (key, limit) {
                if (this.name === "pages") pages++;
                return many.call(this, key, limit);
              };
              const valid = await update(base, "Different");
              proto.get = one;
              proto.getAll = many;
              if (issueReads !== 1) throw new Error("edited issue must be verified exactly once");
              if (reads !== 1 || pages !== 0) throw new Error("unrelated directory image read");
              if (!valid.ok) throw new Error(valid.error.code);
              const latest = await current();
              const span = IDBKeyRange.bound([workspace], [workspace, []]);
              const manifest = () =>
                request(db.transaction("directory").objectStore("directory").count(span));
              if (await manifest()) throw new Error("redundant digest table");
              const addresses = await request(
                db.transaction("pages").objectStore("pages").getAllKeys(span),
              );
              if (addresses.length !== 64) throw new Error("missing addresses");
              // Recreate the previous addressed format. A damaged mirror
              // must block a write, and an abort must leave it intact.
              const catalog = await request(
                db.transaction("workspaces").objectStore("workspaces").get(workspace),
              );
              if (catalog.addressed !== "keys") throw new Error("old header");
              const writer = db.transaction(["directory", "workspaces"], "readwrite");
              for (const address of addresses) {
                if (!Array.isArray(address) || typeof address[2] !== "string")
                  throw new Error("address");
                const hash = address[2];
                const digest = new Uint8Array(
                  Array.from({ length: 32 }, (_, i) =>
                    Number.parseInt(hash.slice(2 * i, 2 * i + 2), 16),
                  ),
                );
                writer.objectStore("directory").add(digest, address.slice(0, 2));
              }
              await request(writer.objectStore("workspaces").put({ ...catalog, addressed: true }));
              const chunk = [workspace, "01"];
              const saved = await request(
                db.transaction("directory").objectStore("directory").get(chunk),
              );
              const damaged = saved.slice();
              damaged[0] ^= 1;
              await put("directory", damaged, chunk);
              const shard = await send(create);
              await put("directory", saved, chunk);
              await put("records", old);
              const snapshot = await window.client.exportArchive(workspace);
              if (snapshot.ok || snapshot.error.code !== "storage")
                throw new Error("stale archive accepted");
              const small = await window.client.exportWorkspace(workspace);
              if (small.ok || small.error.code !== "storage")
                throw new Error("stale bounded export accepted");
              const read = await send({ v: 2, id: "x", method: "issue.get", params: { issue } });
              const overwrite = await update(base, "Overwrite");
              await put("records", latest);
              const restored = await send({
                v: 2,
                id: "x",
                method: "issue.get",
                params: { issue },
              });
              const list = await window.client.list();
              const rev = restored.ok ? restored.value.result.revision : undefined;
              if (!rev) throw new Error("readback");
              let interrupted = false;
              const remove = proto.delete;
              try {
                proto.delete = function (key) {
                  const done = remove.call(this, key);
                  if (this.name === "directory")
                    done.onsuccess = () => {
                      interrupted = true;
                      this.transaction.abort();
                    };
                  return done;
                };
                if ((await update(rev, "Interrupted")).ok) throw new Error("accepted abort");
              } finally {
                proto.delete = remove;
              }
              if (!interrupted || (await manifest()) !== 64)
                throw new Error("lost legacy verification");
              const converted = await update(rev, "Converted");
              if (!converted.ok || (await manifest()) !== 0) throw new Error("conversion");
              const oldWriter = indexedDB.open("formola-local", 5);
              if (
                !(await new Promise<boolean>((resolve) => {
                  oldWriter.onerror = () => resolve(oldWriter.error?.name === "VersionError");
                  oldWriter.onsuccess = () => {
                    oldWriter.result.close();
                    resolve(false);
                  };
                }))
              )
                throw new Error("obsolete writer");
              db.close();
              return { shard, read, overwrite, restored, list };
            },
            { workspace, create, base },
          ),
        );
        const refused = { ok: false, error: { code: "storage" } };
        expect(results).toMatchObject({
          shard: refused,
          read: refused,
          overwrite: refused,
          restored: { ok: true, value: { result: { title: "Different" } } },
          list: { ok: true, value: { items: [{ head: "2" }] } },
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
              delete header.seal;
              delete header.addressed;
              write.objectStore("workspaces").add({ ...header, format: 1 });
              for (const { workspace, kind, id, data } of rows)
                write.objectStore("records").add({ workspace, kind, id, data });
              await complete(write);
              const blocked = await window.client.list();
              old.close();
              const initial = await window.client.list();
              let interrupted = false;
              const add = IDBObjectStore.prototype.add;
              IDBObjectStore.prototype.add = function (data: unknown, key?: IDBValidKey) {
                const result = add.call(this, data, key);
                IDBObjectStore.prototype.add = add;
                result.addEventListener("success", () => {
                  interrupted = true;
                  this.transaction.abort();
                });
                return result;
              };
              const aborted = await send(create);
              IDBObjectStore.prototype.add = add;
              if (!interrupted) throw new Error("missed upgrade interruption");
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
                const request = indexedDB.open("formola-local", 6);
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

layer(engine, { timeout: 90_000, excludeTestServices: true })("Draft recovery", (it) => {
  it.effect(
    "reload, contention, composition and lost receipt without implicit dispatch",
    () =>
      Effect.gen(function* () {
        const { origin, page, context } = yield* launch;
        yield* visit(page, origin);
        const other = yield* Effect.promise(() => context.newPage());
        yield* visit(other, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(() => window.client.create({ name: "Drafts" })),
          ),
        );
        const create = createPayload(incarnation);
        const base = unwrap(yield* send(page, workspace, create)).result.revision;
        const issue = create.params.issue;
        const prefix = { v: 1, incarnation, issue };
        const draft = (tab: Page, options: object | string) => {
          const raw =
            typeof options === "string" ? options : JSON.stringify({ ...prefix, ...options });
          return Effect.promise(() =>
            tab.evaluate(
              ({ workspace, raw }) =>
                window.adapter.editDraft(window.client, workspace, new TextEncoder().encode(raw)),
              { workspace, raw },
            ),
          );
        };
        const read = { action: "read" };
        expect(yield* draft(page, { ...read, incarnation: crypto.randomUUID() })).toMatchObject({
          ok: false,
          error: { code: "stale" },
        });
        expect(
          yield* draft(page, JSON.stringify({ ...prefix, ...read }).replace("{", `{"v":1,`)),
        ).toMatchObject({ ok: false, error: { code: "invalid" } });
        const entry = {
          action: "input",
          generation: null,
          over: "Synthetic",
          field: "title",
          text: "編",
          editedAt: "0",
          composing: true,
          session: crypto.randomUUID(),
        };
        const first = unwrap(yield* draft(page, entry));
        yield* visit(page, origin);
        expect(unwrap(yield* draft(page, read))).toEqual(first);
        const submit = {
          action: "submit",
          field: "title",
          trigger: "blur",
          now: "2100",
          op: crypto.randomUUID(),
        };
        const deferred = unwrap(yield* draft(other, { ...submit, generation: first.generation }));
        expect(deferred.draft).toMatchObject({
          pending: null,
          settled: false,
          composing: ["title"],
        });
        const edits = { ...entry, generation: deferred.generation, text: "編集", composing: false };
        const race = yield* Effect.all([draft(page, edits), draft(other, edits)], {
          concurrency: 2,
        });
        expect(race.filter((r) => r.ok)).toHaveLength(1);
        expect(race.find((r) => !r.ok)).toMatchObject({ error: { code: "stale" } });
        const edited = unwrap(yield* draft(page, read));
        const armed = unwrap(yield* draft(page, { ...submit, generation: edited.generation }));
        expect(armed.draft?.pending).toMatchObject({
          op: submit.op,
          expected: base,
          patch: { title: "編集" },
        });
        const ack = { action: "acknowledge", op: submit.op, generation: armed.generation };
        expect(yield* draft(page, ack)).toMatchObject({ ok: false, error: { code: "absent" } });
        const recover = (
          action: "reconcile" | "retry",
          generation: string | null,
          op = submit.op,
        ) =>
          Effect.promise(() =>
            page.evaluate(
              ({ workspace, review }) =>
                window.adapter.commitDraft(window.client, workspace, review),
              {
                workspace,
                review: { issue, incarnation, action, op, generation: generation ?? "" },
              },
            ),
          );
        expect(unwrap(yield* recover("reconcile", armed.generation))).toEqual(armed);
        expect(yield* recover("retry", armed.generation, crypto.randomUUID())).toMatchObject({
          ok: false,
          error: { code: "stale" },
        });
        const lookup = { v: 2, id: "a", method: "issue.get", params: { issue } };
        expect(unwrap(yield* send(other, workspace, lookup)).result.title).toBe("Synthetic");
        const receipt = unwrap(
          yield* send(other, workspace, {
            v: 2,
            id: "b",
            method: "issue.update",
            params: armed.draft?.pending,
          }),
        );
        const later = unwrap(
          yield* draft(page, { ...edits, generation: armed.generation, text: "Keep later input" }),
        );
        yield* visit(page, origin);
        expect(unwrap(yield* draft(page, read))).toEqual(later);
        expect(yield* draft(page, ack)).toMatchObject({ ok: false, error: { code: "stale" } });
        expect(yield* recover("retry", armed.generation)).toMatchObject({
          ok: false,
          error: { code: "stale" },
        });
        const confirmed = unwrap(yield* recover("reconcile", later.generation));
        expect(confirmed.draft).toMatchObject({
          base: receipt.result.revision,
          pending: null,
          settled: false,
          title: "Keep later input",
          group: { before: "Synthetic", after: "編集" },
        });
        const cancelled = yield* Effect.promise(() =>
          page.evaluate(
            ({ workspace, prefix, generation }) =>
              window.adapter.editDraft(
                window.client,
                workspace,
                new TextEncoder().encode(
                  JSON.stringify({ ...prefix, generation, action: "discard" }),
                ),
                AbortSignal.abort(),
              ),
            { workspace, prefix, generation: confirmed.generation },
          ),
        );
        expect(cancelled).toMatchObject({
          ok: false,
          error: { code: "cancelled", recovery: "check_draft" },
        });
        expect(unwrap(yield* draft(other, read))).toEqual(confirmed);
        const committed = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(
              ({ workspace, incarnation, issue, generation }) =>
                window.adapter.commitDraft(window.client, workspace, {
                  incarnation,
                  issue,
                  generation,
                  field: "title",
                  trigger: "close",
                  now: "2200",
                }),
              { workspace, incarnation, issue, generation: confirmed.generation ?? "" },
            ),
          ),
        );
        expect(committed.draft).toMatchObject({
          pending: null,
          settled: true,
          group: { before: "Synthetic", after: "Keep later input" },
        });
        expect(unwrap(yield* send(other, workspace, lookup)).result.title).toBe("Keep later input");
        const discard = { action: "discard", generation: committed.generation };
        expect(unwrap(yield* draft(other, discard))).toEqual({ generation: null, draft: null });
        expect(unwrap(yield* draft(page, read)).draft).toBeNull();
        yield* visit(page, origin);
        const projection = unwrap(yield* draft(page, { action: "history" }));
        expect(projection.history?.items).toHaveLength(2);
        expect(projection.history?.items[0]).toMatchObject({
          sequence: "3",
          ordinal: "0",
          group: { firstSequence: "2", before: "Synthetic", after: "Keep later input" },
        });
        const raw = unwrap(
          yield* send(page, workspace, {
            v: 2,
            id: "raw",
            method: "issue.history",
            params: { issue },
          }),
        );
        expect(raw.result.items).toHaveLength(3);
        const another = unwrap(
          yield* draft(page, {
            ...entry,
            session: crypto.randomUUID(),
            composing: false,
            over: "Keep later input",
            text: "Retry once",
          }),
        );
        const op = crypto.randomUUID();
        const checkpoint = unwrap(
          yield* draft(page, { ...submit, op, generation: another.generation }),
        );
        yield* visit(page, origin);
        const resumed = unwrap(yield* recover("retry", checkpoint.generation, op));
        expect(resumed.draft?.pending).toBeNull();
        expect(unwrap(yield* send(other, workspace, lookup)).result.title).toBe("Retry once");
        expect(yield* recover("retry", checkpoint.generation, op)).toMatchObject({
          ok: false,
          error: { code: "stale" },
        });
      }),
    90_000,
  );

  it.effect(
    "typed text outlives what other tabs do to the issue and is saved only over the text its writer saw",
    () =>
      Effect.gen(function* () {
        const { origin, page, context } = yield* launch;
        yield* visit(page, origin);
        const other = yield* Effect.promise(() => context.newPage());
        yield* visit(other, origin);
        const { workspace, incarnation } = unwrap(
          yield* Effect.promise(() =>
            page.evaluate(() => window.client.create({ name: "Together" })),
          ),
        );
        const call = (method: string, params: object) =>
          Effect.map(send(other, workspace, { v: 2, id: "a", method, params }), unwrap);
        const make = Effect.gen(function* () {
          const create = createPayload(incarnation);
          unwrap(yield* send(other, workspace, create));
          return create.params.issue;
        });
        const issue = yield* make;
        const look = Effect.map(call("issue.get", { issue }), (reply) => reply.result);
        const change = (method: string, extra: object) =>
          Effect.gen(function* () {
            const { revision } = yield* look;
            const params = { issue, incarnation, op: crypto.randomUUID(), expected: revision };
            return (yield* call(method, { ...params, ...extra })).result.revision;
          });
        const draft = (command: object, about = issue) =>
          Effect.promise(() =>
            page.evaluate(
              ({ workspace, raw }) =>
                window.adapter.editDraft(window.client, workspace, new TextEncoder().encode(raw)),
              {
                workspace,
                raw: JSON.stringify({ v: 1, incarnation, issue: about, ...command }),
              },
            ),
          );
        const save = (generation: string | null, about = issue) =>
          Effect.promise(() =>
            page.evaluate(
              ({ workspace, options }) =>
                window.adapter.commitDraft(window.client, workspace, options),
              {
                workspace,
                options: {
                  incarnation,
                  issue: about,
                  generation: generation ?? "",
                  field: "title" as const,
                  trigger: "blur" as const,
                  now: "2200",
                },
              },
            ),
          );
        const read = { action: "read" };
        const typed = (text: string, generation: string | null, over?: string) => ({
          action: "input",
          field: "title",
          text,
          generation,
          composing: false,
          editedAt: "2000",
          session: crypto.randomUUID(),
          ...(over === undefined ? {} : { over }),
        });
        // Another status is in nobody's way, before the first letter or after it.
        yield* change("issue.update", { patch: { status: "progress" } });
        const first = unwrap(yield* draft(typed("Mine", null, "Synthetic")));
        const moved = yield* change("issue.update", { patch: { status: "review" } });
        expect(unwrap(yield* draft(read)).draft).toMatchObject({ base: moved, stale: [] });
        const saved = unwrap(yield* save(first.generation));
        expect(saved.draft).toMatchObject({ settled: true, title: "Mine" });
        expect(yield* look).toMatchObject({ title: "Mine", status: "review" });

        // Their title is: both stay until somebody chooses.
        yield* change("issue.update", { patch: { title: "Theirs" } });
        const over = unwrap(yield* draft(typed("Mine too", saved.generation, "Mine")));
        expect(over.draft).toMatchObject({ title: "Mine too", stale: ["title"] });
        const on = unwrap(yield* draft(typed("Mine too, longer", over.generation)));
        const held = unwrap(yield* save(on.generation));
        expect(held.draft).toMatchObject({ pending: null, stale: ["title"], unsaved: ["title"] });
        expect((yield* look).title).toBe("Theirs");
        yield* visit(page, origin);
        expect(unwrap(yield* draft(read))).toEqual(held);
        const kept = unwrap(yield* draft(typed("Mine too, longer", held.generation, "Theirs")));
        expect(kept.draft?.stale).toEqual([]);
        const chosen = unwrap(yield* save(kept.generation));
        expect(chosen.draft).toMatchObject({ settled: true, title: "Mine too, longer" });

        // It goes to Trash while somebody types, and comes back.
        const scope = (action: string) =>
          Effect.map(call("issue.deletePreview", { issue, action }), ({ result }) => ({
            viewSequence: result.viewSequence,
            scopeDigest: result.scopeDigest,
          }));
        yield* change("issue.delete", yield* scope("delete"));
        const late = unwrap(
          yield* draft(typed("Typed late", chosen.generation, "Mine too, longer")),
        );
        expect(yield* save(late.generation)).toMatchObject({
          ok: false,
          error: { code: "absent", outcome: "unchanged" },
        });
        expect(unwrap(yield* draft(read))).toEqual(late);
        yield* change("issue.restore", yield* scope("restore"));
        expect(unwrap(yield* save(late.generation)).draft).toMatchObject({ settled: true });
        expect((yield* look).title).toBe("Typed late");

        // A reply waits like any other text, under the identity its comment will have.
        const reply = { field: "comment", comment: crypto.randomUUID() };
        const { generation } = unwrap(yield* draft(read));
        const text = "Half a reply";
        const half = unwrap(yield* draft({ action: "input", ...reply, text, generation }));
        const notes = [{ comment: reply.comment, text }];
        expect(half.draft).toMatchObject({ unsaved: [], settled: false, notes });
        yield* visit(page, origin);
        expect(unwrap(yield* draft(read))).toEqual(half);
        const gone = { action: "escape", ...reply, generation: half.generation };
        expect(unwrap(yield* draft(gone)).draft).toMatchObject({ settled: true, notes: [] });

        // Sixty-four issues can hold unsaved text. A finished one takes no place.
        let next = yield* make;
        for (let held = 1; held < 64; held++) {
          unwrap(yield* draft(typed(`Unsaved ${held}`, null, "Synthetic"), next));
          next = yield* make;
        }
        unwrap(yield* draft(typed("The last place", null, "Synthetic"), next));
        const full = yield* make;
        expect(yield* draft(typed("One too many", null, "Synthetic"), full)).toMatchObject({
          ok: false,
          error: { code: "limit", outcome: "unchanged" },
        });
        expect(unwrap(yield* draft(read)).draft).toBeNull();
        const history = unwrap(yield* draft({ action: "history" })).history;
        expect(history?.items.some((item) => "group" in item)).toBe(true);
        expect(unwrap(yield* draft(read, next)).draft?.title).toBe("The last place");
      }),
    90_000,
  );
});
