import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Schema from "effect/Schema";
import {
  Batch,
  BrowserList,
  type Engine,
  history_length,
  select_keys,
  verified,
} from "../gen/formola_web.js";
import { faultCodes } from "../gen/version";
import { failure, HostError, maxRows, Platform, uuid, workspaceLimit } from "./boundary";

const databaseName = "formola-local";
const version = 2;
const registry = "workspaces";
const records = "records";
const editorDatabase = "formola-editor";
const drafts = "drafts";
export const draftLimit = 4 * 1024 * 1024;
const draftCount = 8;

export const draftKey = Schema.Tuple([uuid, uuid, uuid, uuid]);
export type DraftKey = typeof draftKey.Type;
export type DraftCopy = { revision: string; bytes: Uint8Array };
type DraftChange = { expected: string | null; next: DraftCopy | null };

const headerShape = Schema.Struct({
  workspace: uuid,
  name: Schema.String,
  incarnation: uuid,
  prefix: Schema.String,
  head: Schema.String,
  sample: Schema.Boolean,
  generation: uuid,
  format: Schema.Literals([1, version]),
  bytes: Schema.Int,
  count: Schema.Int,
});
type Header = typeof headerShape.Type;
export type Workspace = Omit<Header, "generation" | "format" | "bytes" | "count">;

function header(value: unknown): Header {
  if (
    !Schema.is(headerShape)(value) ||
    value.count < 1 ||
    value.count > maxRows ||
    value.bytes < 1 ||
    value.bytes > workspaceLimit
  )
    throw failure("storage");
  return value;
}

function info({ workspace, name, incarnation, prefix, head, sample }: Workspace): Workspace {
  return { workspace, name, incarnation, prefix, head, sample };
}

function storageFailure(reason: unknown): HostError {
  if (reason instanceof DOMException) {
    switch (reason.name) {
      case "VersionError":
        return failure("incompatible");
      case "QuotaExceededError":
        return new HostError({
          code: "storage",
          outcome: "unchanged",
          retryable: false,
          recovery: "export_free_space",
        });
      case "SecurityError":
        return failure("unavailable");
      case "InvalidStateError":
        return failure("busy");
    }
  }
  return failure("storage");
}

function open(factory: IDBFactory | undefined, cache: Projection, editor: boolean) {
  return Effect.callback<IDBDatabase, HostError>((resume, signal) => {
    if (!factory) {
      resume(Effect.fail(failure("unavailable")));
      return;
    }
    if (cache.connection) {
      resume(Effect.succeed(cache.connection));
      return;
    }
    let request: IDBOpenDBRequest;
    try {
      request = editor ? factory.open(editorDatabase, 1) : factory.open(databaseName, version);
    } catch (e) {
      resume(Effect.fail(storageFailure(e)));
      return;
    }
    let abandoned = false;
    request.onblocked = () => {
      abandoned = true;
      resume(Effect.fail(failure("busy")));
    };
    request.onupgradeneeded = (event) => {
      if (abandoned || signal.aborted) {
        request.transaction?.abort();
        return;
      }
      if (editor) {
        if (event.oldVersion === 0) request.result.createObjectStore(drafts, { keyPath: "key" });
        return;
      }
      // The key paths are unchanged. Refuse v1 writers after this point,
      // but convert each legacy workspace only during its next real edit.
      if (event.oldVersion === 1) return;
      request.result.createObjectStore(registry, { keyPath: "workspace" });
      request.result.createObjectStore(records, { keyPath: ["workspace", "kind", "id"] });
    };
    request.onerror = () => resume(Effect.fail(storageFailure(request.error)));
    request.onsuccess = () => {
      const db = request.result;
      if (abandoned || signal.aborted) {
        db.close();
        return;
      }
      cache.connection = db;
      db.onversionchange = db.onclose = () => cache.disconnect(db);
      resume(Effect.succeed(db));
    };
    // IDBOpenDBRequest cannot be canceled. Close any late handle above.
    return Effect.sync(() => {
      abandoned = true;
    });
  });
}

// No promise, logger or unrelated effect may cross this callback turn.
// The result is delivered only on transaction completion. Discard projection
// changes on abort, even when individual requests have already succeeded.
type Driver<A> = {
  tx: IDBTransaction;
  queue: (result: A) => void;
  guard: <E>(fn: (arg: E) => void) => (arg: E) => void;
  dispose: (fn: (committed: boolean) => void) => void;
};
function transaction<A>(
  db: IDBDatabase,
  until: number,
  write: boolean,
  start: (driver: Driver<A>) => void,
  stores: string[],
) {
  return Effect.callback<A, HostError>((resume, signal) => {
    let tx: IDBTransaction;
    try {
      tx = write
        ? db.transaction(stores, "readwrite", { durability: "strict" })
        : db.transaction(stores, "readonly");
    } catch (reason) {
      resume(Effect.fail(storageFailure(reason)));
      return;
    }
    let result: { value: A } | undefined;
    let error: Effect.Effect<never, HostError> | undefined;
    let finalizer: ((committed: boolean) => void) | undefined;
    let underlying: DOMException | null = null;
    const abort = () => {
      try {
        tx.abort();
      } catch {
        /* If already committed, the caller must reconcile. */
      }
    };
    const guard =
      <E>(run: (event: E) => void) =>
      (event: E) => {
        if (error) return;
        try {
          if (signal.aborted) throw failure("cancelled");
          if (performance.now() >= until) throw failure("timeout");
          run(event);
          if (performance.now() >= until) throw failure("timeout");
        } catch (e) {
          if (e instanceof HostError) error = Effect.fail(e);
          else if (e instanceof DOMException) error = Effect.fail(storageFailure(e));
          else error = Effect.die(e);
          abort();
        }
      };
    const finish = (ok: boolean, exit: Effect.Effect<A, HostError>) => {
      try {
        finalizer?.(ok);
        resume(exit);
      } catch (e) {
        resume(Effect.die(e));
      }
    };
    tx.onerror = (event) => {
      if (event.target instanceof IDBRequest) underlying = event.target.error;
    };
    tx.onabort = () => finish(false, error ?? Effect.fail(storageFailure(underlying ?? tx.error)));
    tx.oncomplete = () => {
      if (error || !result) finish(false, Effect.fail(failure("storage", true)));
      else finish(true, Effect.succeed(result.value));
    };
    guard(start)({
      tx,
      guard,
      queue: (value) => {
        result = { value };
      },
      dispose: (fn) => {
        finalizer = fn;
      },
    });
    return Effect.sync(abort);
  });
}

function use<A>(
  cache: Projection,
  until: number,
  write: boolean,
  start: (driver: Driver<A>) => void,
  editor = false,
) {
  return Effect.scoped(
    Effect.gen(function* () {
      const host = yield* Platform;
      const resource = yield* Effect.acquireRelease(
        open(host.database, cache, editor),
        (db, exit) =>
          Effect.sync(() => {
            if (Exit.isFailure(exit)) cache.disconnect(db);
          }),
        { interruptible: true },
      );
      return yield* transaction(
        resource,
        until,
        write,
        start,
        editor ? [drafts] : [registry, records],
      );
    }),
  );
}

export function list(cache: Projection, until: number, cursor?: string) {
  return use<{ items: Workspace[]; next: string | null }>(
    cache,
    until,
    false,
    ({ tx, guard, queue }) => {
      const read = tx
        .objectStore(registry)
        .getAll(cursor ? IDBKeyRange.lowerBound(cursor, true) : undefined, 51);
      read.onsuccess = guard(() => {
        const items = read.result.slice(0, 50).map((value) => info(header(value)));
        queue({ items, next: read.result.length > 50 ? (items.at(-1)?.workspace ?? null) : null });
      });
    },
  );
}

const draftShape = Schema.Struct({
  key: draftKey,
  revision: uuid,
  bytes: Schema.Uint8Array,
});

// Editor checkpoints are private bytes, not workspace authority. Compare
// the journal revision inside the transaction before replacing or discarding.
export function draft(cache: Projection, key: DraftKey, until: number, change?: DraftChange) {
  return use<DraftCopy | null>(
    cache,
    until,
    change !== undefined,
    ({ tx, guard, queue }) => {
      const store = tx.objectStore(drafts);
      const lookup = store.get([...key]);
      lookup.onsuccess = guard(() => {
        const value: unknown = lookup.result;
        let prior: DraftCopy | null = null;
        if (value !== undefined) {
          if (
            !Schema.is(draftShape)(value) ||
            value.key.some((part, i) => part !== key[i]) ||
            value.bytes.byteLength === 0 ||
            value.bytes.byteLength > draftLimit
          )
            throw failure("storage");
          prior = { revision: value.revision, bytes: value.bytes };
        }
        if (!change) {
          queue(prior);
          return;
        }
        if (change.expected !== (prior?.revision ?? null)) throw failure("stale");
        const next = change.next;
        if (!next) {
          if (prior) store.delete([...key]);
        } else if (prior) {
          store.put({ key, ...next });
        } else {
          const count = store.count();
          count.onsuccess = guard(() => {
            if (count.result >= draftCount) throw failure("limit");
            store.add({ key, ...next });
          });
        }
        queue(next);
      });
    },
    true,
  );
}

function row(value: unknown, workspace: string, format: Header["format"]) {
  if (
    typeof value !== "object" ||
    value === null ||
    !("workspace" in value) ||
    value.workspace !== workspace ||
    !("id" in value) ||
    typeof value.id !== "string" ||
    value.id.length > 128 ||
    !("kind" in value) ||
    typeof value.kind !== "string" ||
    value.kind.length > 32 ||
    !("data" in value) ||
    !(value.data instanceof Uint8Array) ||
    !value.data.length ||
    value.data.byteLength > workspaceLimit
  )
    throw failure("storage");
  const digest = "digest" in value ? value.digest : undefined;
  if (
    format === 1
      ? digest !== undefined
      : !(digest instanceof Uint8Array) || digest.byteLength !== 32
  )
    throw failure("storage");
  return {
    id: value.id,
    kind: value.kind,
    data: value.data,
    digest: digest instanceof Uint8Array ? digest : undefined,
  };
}

// At most one successful generation is retained per explicit client. The
// generation read inside each transaction is the only permission to reuse it.
export class Projection {
  private current?: { token: string; engine: Engine } | undefined;
  private compact?: { token: string; view: BrowserList } | undefined;
  private disposed = false;
  connection?: IDBDatabase | undefined;
  disconnect(db: IDBDatabase) {
    db.close();
    if (this.connection === db) this.connection = undefined;
  }
  take(token: string) {
    const hit = this.current;
    this.current = undefined;
    if (!hit) return undefined;
    if (hit.token === token) return hit.engine;
    hit.engine.free();
    return undefined;
  }
  retain(token: string, engine: Engine) {
    this.clear();
    if (this.disposed) engine.free();
    else this.current = { token, engine };
  }
  takeList(token: string) {
    const hit = this.compact;
    this.compact = undefined;
    if (!hit) return undefined;
    if (hit.token === token) return hit.view;
    hit.view.free();
    return undefined;
  }
  retainList(token: string, view: BrowserList) {
    this.clear();
    if (this.disposed) view.free();
    else this.compact = { token, view };
  }
  clear() {
    this.current?.engine.free();
    this.current = undefined;
    this.compact?.view.free();
    this.compact = undefined;
  }
  close() {
    this.disposed = true;
    if (this.connection) this.disconnect(this.connection);
    this.clear();
  }
}

// Bound pending IndexedDB requests even for a large import. The next page
// is enqueued inside the final success callback, while the transaction lives.
function applyDelta<A>(
  d: Driver<A>,
  initial: Header | undefined,
  meta: Workspace,
  batch: Batch,
  token: string,
  refresh?: (kind: string, id: string, data: Uint8Array, digest: Uint8Array) => void,
) {
  const store = d.tx.objectStore(records);
  const snapshot = initial?.format !== version;
  if (initial && snapshot) store.delete(IDBKeyRange.bound([meta.workspace], [meta.workspace, []]));
  let count = snapshot ? 0 : initial.count;
  let bytes = snapshot ? 0 : initial.bytes;
  let pending = 0;
  const completed = d.guard(() => {
    if (--pending === 0) page();
  });
  const page = () => {
    for (let i = 0; i < 128; i++) {
      const record = batch.pop();
      if (!record) break;
      const kind = record.kind();
      const id = record.key();
      const digest = record.digest(meta.workspace);
      const data = record.take();
      refresh?.(kind, id, data, digest);
      const next = { workspace: meta.workspace, kind, id, data, digest };
      pending++;
      if (snapshot) {
        store.add(next).onsuccess = completed;
        count++;
        bytes += data.byteLength;
        continue;
      }
      const key = [meta.workspace, kind, id];
      const before = store.get(key);
      before.onsuccess = d.guard(() => {
        if (before.result !== undefined) {
          const old = row(before.result, meta.workspace, version);
          if (!old.digest || !verified(meta.workspace, kind, id, old.data, old.digest))
            throw failure("storage");
          count--;
          bytes -= old.data.byteLength;
        }
        if (data.byteLength === 0) store.delete(key).onsuccess = completed;
        else {
          store.put(next).onsuccess = completed;
          count++;
          bytes += data.byteLength;
        }
      });
    }
    if (pending) return;
    if (bytes < 1 || count < 1) throw failure("storage");
    if (bytes > workspaceLimit || count > maxRows) throw failure("limit");
    d.tx.objectStore(registry).put({ ...meta, generation: token, format: version, bytes, count });
  };
  page();
}

export type Job<A> = {
  workspace: string;
  token: string | undefined;
  verify?: boolean;
  browse?: boolean;
  request?: Uint8Array;
  page?: ((raw: string) => A) | undefined;
  until: number;
  cache: Projection;
  create?: { incarnation: string; make: () => Engine };
  decide: (engine: Engine, meta: Workspace) => A;
};

// WASM returns only sanitized protocol error codes. Other JS exceptions
// (including traps) remain defects and abort the entire transaction.
export function execute<A>(job: Job<A>) {
  const { workspace, cache, create } = job;
  return use<A>(cache, job.until, job.token !== undefined, (d) => {
    let engine: Engine | undefined;
    let listView: BrowserList | undefined;
    let listToken: string | undefined;
    let batch: Batch | undefined;
    let token: string | undefined;
    d.dispose((committed) => {
      batch?.free();
      if (engine && committed && token) {
        if (engine.reusable()) cache.retain(token, engine);
        else {
          engine.free();
          if (token === job.token) cache.clear();
        }
        if (token === job.token) {
          try {
            const channel = new BroadcastChannel("formola:refresh");
            try {
              channel.postMessage(null);
            } finally {
              channel.close();
            }
          } catch {
            /* Other clients must re-read on foreground anyway. */
          }
        }
      } else engine?.free();
      if (listView && committed && listToken) cache.retainList(listToken, listView);
      else listView?.free();
    });
    const wasm = <T>(run: () => T): T => {
      try {
        return run();
      } catch (error) {
        if (typeof error === "string" && faultCodes.has(error)) throw failure(error);
        throw error;
      }
    };
    const ready = (handle: Engine, prior?: Header) => {
      engine = handle;
      const incarnation = create?.incarnation ?? prior?.incarnation;
      if (!incarnation) throw failure("storage");
      const before = handle.head();
      const meta = {
        workspace,
        incarnation,
        head: before,
        name: handle.name(),
        sample: handle.is_sample(),
        prefix: handle.prefix(),
      };
      if (
        prior &&
        (!handle.current(workspace, incarnation, prior.head) ||
          meta.name !== prior.name ||
          meta.prefix !== prior.prefix ||
          meta.sample !== prior.sample)
      )
        throw failure("storage");
      const result = wasm(() => job.decide(handle, meta));
      if (!prior || handle.head() !== before) {
        if (!job.token) throw failure("internal");
        token = job.token;
        batch = wasm(() => handle.batch(prior?.format !== version));
        const head = handle.head();
        const view = prior && !handle.reusable() ? cache.takeList(prior.generation) : undefined;
        if (view) {
          listView = view;
          listToken = job.token;
        }
        applyDelta(
          d,
          prior,
          { ...meta, head, name: handle.name(), sample: handle.is_sample() },
          batch,
          job.token,
          view
            ? (kind, id, data, digest) => {
                if (kind === "issue" || kind === "local")
                  wasm(() => view.apply(head, kind, id, data, digest));
              }
            : undefined,
        );
      } else token = prior.generation;
      d.queue(result);
    };
    const read = d.tx.objectStore(registry).get(workspace);
    read.onsuccess = d.guard(() => {
      if (create) {
        if (read.result !== undefined) throw failure("denied");
        ready(wasm(create.make));
        return;
      }
      if (read.result === undefined) throw failure("absent");
      const h = header(read.result);
      if (h.workspace !== workspace) throw failure("storage");
      const store = d.tx.objectStore(records);
      const whole = IDBKeyRange.bound([workspace], [workspace, []]);
      const storageCount = () => store.count(whole);
      const historyTail = () =>
        store.openCursor(
          IDBKeyRange.bound([workspace, "history"], [workspace, "history", []]),
          "prev",
        );
      const historySize = (tail: IDBCursorWithValue | null) => {
        if (!tail) return 0;
        const item = row(tail.value, workspace, h.format);
        const digest = item.digest;
        if (item.kind !== "history" || !digest) throw failure("storage");
        return wasm(() => history_length(workspace, item.id, item.data, digest));
      };
      const packet = h.format === version ? job.request : undefined;
      if (packet) {
        const keys = wasm(() => select_keys(packet));
        if (keys.length) {
          const loading = new Batch();
          batch = loading;
          let remaining = keys.length / 2 + 2;
          let changes = 0;
          const loaded = () => {
            if (--remaining === 0) {
              batch = undefined;
              const selected = wasm(() =>
                loading.select(workspace, h.incarnation, h.head, changes, packet),
              );
              const [start, end] = selected.change_range();
              if (start === undefined || end === undefined || start === end) {
                ready(selected, h);
              } else {
                engine = selected;
                const from = [workspace, "history", start.toString().padStart(20, "0")];
                const to = [workspace, "history", []];
                const next = store.openCursor(IDBKeyRange.bound(from, to));
                next.onsuccess = d.guard(() => {
                  const cursor = next.result;
                  if (!cursor) throw failure("storage");
                  const item = row(cursor.value, workspace, h.format);
                  const digest = item.digest;
                  if (item.kind !== "history" || !digest) throw failure("storage");
                  if (wasm(() => selected.change_page(item.id, item.data, digest)))
                    ready(selected, h);
                  else cursor.continue();
                });
              }
            }
          };
          const stored = storageCount();
          stored.onsuccess = d.guard(() => {
            if (stored.result !== h.count) throw failure("storage");
            loaded();
          });
          const tail = historyTail();
          tail.onsuccess = d.guard(() => {
            changes = historySize(tail.result);
            loaded();
          });
          for (let i = 0; i < keys.length; i += 2) {
            const kind = keys[i];
            const id = keys[i + 1];
            if (!kind || !id) throw failure("internal");
            const lookup = store.get([workspace, kind, id]);
            lookup.onsuccess = d.guard(() => {
              if (lookup.result !== undefined) {
                const item = row(lookup.result, workspace, h.format);
                const digest = item.digest;
                if (item.kind !== kind || item.id !== id || !digest) throw failure("storage");
                wasm(() => loading.push_verified(workspace, kind, id, item.data, digest));
              }
              loaded();
            });
          }
          return;
        }
      }
      const hydrate = () => {
        const browse = job.browse && h.format === version;
        const hit = cache.take(h.generation);
        if (hit && (job.verify || h.format === 1 || (!browse && hit.partial()))) hit.free();
        else if (hit) engine = hit;
        // Recheck physical existence in the same transaction even when this
        // client has the generation or needs only a subset of its records.
        if (engine || browse) {
          const stored = storageCount();
          stored.onsuccess = d.guard(() => {
            if (stored.result !== h.count) throw failure("storage");
            if (engine) ready(engine, h);
          });
          if (engine) return;
        }
        // The remaining partial route needs only the local and person rows.
        const from = browse ? [workspace, "local"] : [workspace];
        const to = browse ? [workspace, "person", []] : [workspace, []];
        const history = browse ? historyTail() : undefined;
        batch = new Batch();
        let count = 0;
        let bytes = 0;
        const page = (after?: string[]) => {
          const range = IDBKeyRange.bound(after ?? from, to, !!after);
          const get = store.getAll(range, 128);
          get.onsuccess = d.guard(() => {
            let last: string[] | undefined;
            const loading = batch;
            if (!loading) throw failure("storage");
            for (const entry of get.result) {
              const item = row(entry, workspace, h.format);
              bytes += item.data.byteLength;
              if (++count > h.count || bytes > h.bytes) throw failure("storage");
              wasm(() =>
                item.digest
                  ? loading.push_verified(workspace, item.kind, item.id, item.data, item.digest)
                  : loading.push(item.kind, item.id, item.data),
              );
              last = [workspace, item.kind, item.id];
            }
            if (get.result.length === 128) {
              page(last);
              return;
            }
            if (!history && (count !== h.count || bytes !== h.bytes)) throw failure("storage");
            // The checked last physical page gives the logical cursor.
            const changes = historySize(history?.result ?? null);
            batch = undefined;
            ready(
              wasm(() =>
                history
                  ? loading.browse(workspace, h.incarnation, h.head, changes)
                  : loading.hydrate(workspace, h.incarnation, h.head),
              ),
              h,
            );
          });
        };
        page();
      };
      const project = job.page;
      if (!packet || !project || !wasm(() => BrowserList.supports(packet))) {
        hydrate();
        return;
      }
      const stored = storageCount();
      stored.onsuccess = d.guard(() => {
        if (stored.result !== h.count) throw failure("storage");
      });
      const readPage = (view: BrowserList) => {
        if (!view.matches(h.name, h.prefix, h.sample)) throw failure("storage");
        const ids = wasm(() => view.select(packet));
        if (ids.length > h.count) throw failure("storage");
        let pending = 0;
        let offset = 0;
        const finish = () => {
          d.queue(project(wasm(() => view.finish())));
          listToken = h.generation;
        };
        const related = () => {
          const kind = view.related_kind();
          if (!kind) {
            finish();
            return;
          }
          let visited = 0;
          let bytes = 0;
          const from = [workspace, kind];
          const to = [workspace, kind, []];
          const consume = (key: IDBValidKey, value: unknown) => {
            const item = row(value, workspace, h.format);
            const digest = item.digest;
            bytes += item.data.byteLength;
            if (
              item.kind !== kind ||
              !digest ||
              ++visited > h.count ||
              bytes > h.bytes ||
              indexedDB.cmp(key, [workspace, kind, item.id]) !== 0
            )
              throw failure("storage");
            return wasm(() => view.related(kind, item.id, item.data, digest));
          };
          const bulk = (
            store as IDBObjectStore & {
              getAllRecords?: (options: {
                query: IDBKeyRange;
                direction: "prev";
                count: number;
              }) => IDBRequest<{ primaryKey: IDBValidKey; value: unknown }[]>;
            }
          ).getAllRecords;
          if (typeof bulk === "function") {
            const collect = (before?: IDBValidKey) => {
              const query = IDBKeyRange.bound(from, before ?? to, false, before !== undefined);
              const request = bulk.call(store, { query, direction: "prev", count: 64 });
              request.onsuccess = d.guard(() => {
                for (const entry of request.result) {
                  if (consume(entry.primaryKey, entry.value)) {
                    finish();
                    return;
                  }
                }
                const last = request.result.at(-1);
                if (request.result.length === 64 && last) collect(last.primaryKey);
                else finish();
              });
            };
            collect();
            return;
          }
          const query = store.openCursor(IDBKeyRange.bound(from, to), "prev");
          query.onsuccess = d.guard(() => {
            const cursor = query.result;
            if (!cursor || consume(cursor.primaryKey, cursor.value)) finish();
            else cursor.continue();
          });
        };
        const fetchPage = () => {
          const end = Math.min(ids.length, offset + 128);
          while (offset < end) {
            const id = ids[offset++];
            if (!id) throw failure("storage");
            pending++;
            const get = store.get([workspace, "issue", id]);
            get.onsuccess = d.guard(() => {
              const item = row(get.result, workspace, h.format);
              const digest = item.digest;
              if (item.kind !== "issue" || item.id !== id || !digest) throw failure("storage");
              wasm(() => view.detail(id, item.data, digest));
              if (--pending === 0) fetchPage();
            });
          }
          if (pending === 0) related();
        };
        fetchPage();
      };
      listView = cache.takeList(h.generation);
      if (listView) {
        readPage(listView);
        return;
      }
      // An older full projection is unnecessary once building this one.
      cache.clear();
      const local = store.get([workspace, "local", "0"]);
      local.onsuccess = d.guard(() => {
        const item = row(local.result, workspace, h.format);
        const digest = item.digest;
        if (item.kind !== "local" || item.id !== "0" || !digest) throw failure("storage");
        const view = wasm(() =>
          BrowserList.start(workspace, h.incarnation, h.head, item.data, digest),
        );
        listView = view;
        const to = [workspace, "issue", []];
        let examined = 0;
        let bytes = 0;
        const collect = (after?: string) => {
          const from = after ? [workspace, "issue", after] : [workspace, "issue"];
          const query = store.getAll(IDBKeyRange.bound(from, to, after !== undefined), 128);
          query.onsuccess = d.guard(() => {
            let last: string | undefined;
            for (const value of query.result) {
              const r = row(value, workspace, h.format);
              const sum = r.digest;
              bytes += r.data.byteLength;
              if (r.kind !== "issue" || !sum || ++examined > h.count || bytes > h.bytes)
                throw failure("storage");
              wasm(() => view.candidate(r.id, r.data, sum));
              last = r.id;
            }
            if (query.result.length === 128) collect(last);
            else readPage(view);
          });
        };
        collect();
      });
    });
  });
}

// Notifications have no authority and carry no user data. Re-read on every
// hint and on foreground. There is no loop or polling timer while idle.
export const waitForChange = Effect.scoped(
  Effect.gen(function* () {
    const channel = yield* Effect.acquireRelease(
      Effect.try({
        try: () => new BroadcastChannel("formola:refresh"),
        catch: () => failure("unavailable"),
      }),
      (value) => Effect.sync(() => value.close()),
    );
    return yield* Effect.callback<void>((resume) => {
      channel.onmessage = () => resume(Effect.void);
      return Effect.sync(() => {
        channel.onmessage = null;
      });
    });
  }),
);
