import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Schema from "effect/Schema";
import {
  Batch,
  checked_page,
  Directory,
  type Engine,
  history_length,
  Journal,
  settled_draft,
  verified,
} from "../gen/formola_web.js";
import { faultCodes } from "../gen/version";
import {
  failure,
  HostError,
  maxRows,
  Platform,
  transferLimit,
  uuid,
  workspaceLimit,
} from "./boundary";

const databaseName = "formola-local";
export const version = 2;
const databaseVersion = 6;
export const images = "pages";
const shards = 64;
const shard = (n: number) => String(n).padStart(2, "0");
export const address = (digests: Uint8Array, n: number) => digests.slice(32 * n, 32 * (n + 1));
export const indexStore = "directory";
const octets = Array.from({ length: 256 }, (_, n) => n.toString(16).padStart(2, "0"));
export function hex(bytes: Uint8Array) {
  let result = "";
  for (const b of bytes) result += octets[b];
  return result;
}
export const registry = "workspaces";
export const records = "records";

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
  addressed: Schema.optionalKey(Schema.Literals([true, "keys"])),
  packed: Schema.optionalKey(Schema.Literal(true)),
  count: Schema.Int,
  seal: Schema.optionalKey(Schema.String.check(Schema.isPattern(/^[a-f0-9]{64}$/))),
});
export type Header = typeof headerShape.Type;
export type Workspace = Omit<
  Header,
  "generation" | "format" | "bytes" | "count" | "seal" | "addressed" | "packed"
>;

export function header(value: unknown): Header {
  if (
    !Schema.is(headerShape)(value) ||
    (value.addressed && !value.seal) ||
    (value.packed && !value.addressed) ||
    (value.format === 1 && value.seal !== undefined) ||
    value.count < 1 ||
    value.count > maxRows ||
    value.bytes < 1 ||
    value.bytes > workspaceLimit
  )
    throw failure("storage");
  return value;
}

export function info({ workspace, name, incarnation, prefix, head, sample }: Workspace): Workspace {
  return { workspace, name, incarnation, prefix, head, sample };
}

export function storageFailure(reason: unknown): HostError {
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

export function open(factory: IDBFactory | undefined, cache: Projection) {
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
      request = factory.open(databaseName, databaseVersion);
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
      // The key paths are unchanged. Refuse v1 writers after this point,
      // but convert each legacy workspace only during its next real edit.
      // A v4 writer must not drop the packed base during a partial edit.
      // A v5 writer still expects a second digest manifest.
      if (event.oldVersion >= 4) return;
      request.result.createObjectStore(images);
      request.result.createObjectStore("imports");
      if (event.oldVersion >= 3) return;
      request.result.createObjectStore(indexStore);
      request.result.createObjectStore("drafts");
      request.result.createObjectStore("preferences");
      if (event.oldVersion !== 0) return;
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
export type Driver<A> = {
  tx: IDBTransaction;
  queue: (result: A) => void;
  guard: <E>(fn: (arg: E) => void) => (arg: E) => void;
  dispose: (fn: (committed: boolean) => void) => void;
};
export function transaction<A>(
  db: IDBDatabase,
  until: number,
  write: boolean,
  start: (driver: Driver<A>) => void,
  stores = [registry, records, indexStore, images, "drafts"],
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
      if (event.target instanceof IDBRequest && (!underlying || underlying.name === "AbortError"))
        underlying = event.target.error;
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
        const before = finalizer;
        finalizer = before
          ? (ok) => {
              try {
                fn(ok);
              } finally {
                before(ok);
              }
            }
          : fn;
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
) {
  return Effect.scoped(
    Effect.gen(function* () {
      const host = yield* Platform;
      const resource = yield* Effect.acquireRelease(
        open(host.database, cache),
        (db, exit) =>
          Effect.sync(() => {
            if (Exit.isFailure(exit)) cache.disconnect(db);
          }),
        { interruptible: true },
      );
      return yield* transaction(resource, until, write, start);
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

export function row(value: unknown, workspace: string, format: Header["format"]) {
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
    value.data.byteLength > transferLimit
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

// An imported issue can have an immutable base and one current row. An
// edit replaces only the latter. The Rust directory always commits the
// logical value. The registry accounts for ALL physical bytes and keys.
type Stored = { workspace: string; kind: string; id: string; data: Uint8Array; digest: Uint8Array };
const packedRows = 128;
export const packedBytes = 256 * 1024;

export function pack(
  store: IDBObjectStore,
  workspace: string,
  input: Stored[],
  completed?: (event: Event) => void,
) {
  input.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  let count = 0;
  for (let i = 0; i < input.length; ) {
    let size = 0;
    const start = i;
    while (i < input.length && i - start < packedRows) {
      const next = input[i];
      if (!next || next.data.length > packedBytes) throw failure("storage");
      if (size + next.data.length > packedBytes) break;
      size += next.data.length;
      i++;
    }
    // Structured clone preserves shared backing. Avoid allocating two
    // independent ArrayBuffers per issue on every page read. The typed
    // views and per-row verification are identical to individual reads.
    const bytes = new Uint8Array(size + 32 * (i - start));
    let at = 0;
    const items = input.slice(start, i).map(({ id, data, digest }) => {
      bytes.set(digest, at);
      const hash = bytes.subarray(at, at + 32);
      at += 32;
      bytes.set(data, at);
      const body = bytes.subarray(at, at + data.length);
      at += data.length;
      return { workspace, kind: "issue", id, digest: hash, data: body };
    });
    const req = store.add({ workspace, kind: "base", id: input[i - 1]?.id, items });
    if (completed) req.onsuccess = completed;
    count++;
  }
  return count;
}

function block(value: unknown, workspace: string) {
  if (
    !value ||
    typeof value !== "object" ||
    !("kind" in value) ||
    value.kind !== "base" ||
    !("workspace" in value) ||
    value.workspace !== workspace ||
    !("id" in value) ||
    !("items" in value) ||
    !Array.isArray(value.items) ||
    !value.items.length ||
    value.items.length > packedRows
  )
    throw failure("storage");
  const rows = new Map<string, unknown>();
  let last = "",
    size = 0;
  for (const item of value.items) {
    const r = row(item, workspace, version);
    size += r.data.length;
    if (r.kind !== "issue" || r.id <= last || size > packedBytes) throw failure("storage");
    rows.set(r.id, item);
    last = r.id;
  }
  if (last !== value.id) throw failure("storage");
  return { last, rows };
}

function above(workspace: string, kind: string, after?: string, exclusive = true) {
  return IDBKeyRange.bound(
    after === undefined ? [workspace, kind] : [workspace, kind, after],
    [workspace, kind, []],
    after !== undefined && exclusive,
  );
}

// Merge one sorted interval at a time. Stop at the first unfinished input
// even if there are thousands of inserts between two base keys. "after"
// alone is sufficient to resume in another checked transaction.
export function issuePage<A>(
  d: Driver<A>,
  workspace: string,
  after: string | undefined,
  visit: (rows: unknown[], keys: number, bytes: number, last?: string) => void,
) {
  const store = d.tx.objectStore(records);
  const get = store.get(above(workspace, "base", after));
  get.onsuccess = d.guard(() => {
    const page = get.result === undefined ? undefined : block(get.result, workspace);
    const read = store.getAll(
      page
        ? IDBKeyRange.bound(
            after === undefined ? [workspace, "issue"] : [workspace, "issue", after],
            [workspace, "issue", page.last],
            after !== undefined,
          )
        : above(workspace, "issue", after),
      packedRows + 1,
    );
    read.onsuccess = d.guard(() => {
      const more = read.result.length > packedRows;
      const stop = more ? row(read.result[packedRows - 1], workspace, version).id : page?.last;
      const rows = new Map<string, unknown>();
      let bytes = 0;
      if (page) {
        for (const [id, raw] of page.rows) {
          if ((after !== undefined && id <= after) || (stop !== undefined && id > stop)) continue;
          rows.set(id, raw);
          bytes += row(raw, workspace, version).data.length;
        }
      }
      const current = read.result.slice(0, packedRows);
      for (const raw of current) {
        const r = row(raw, workspace, version);
        if (r.kind !== "issue") throw failure("storage");
        const prior = rows.get(r.id);
        if (prior) {
          const old = row(prior, workspace, version);
          if (!old.digest || !verified(workspace, "issue", old.id, old.data, old.digest))
            throw failure("storage");
        }
        rows.set(r.id, raw);
        bytes += r.data.length;
      }
      visit(
        [...rows.keys()].sort().map((id) => rows.get(id)),
        current.length + (page && !more ? 1 : 0),
        bytes,
        stop,
      );
    });
  });
}

// At most one successful generation is retained per explicit client. The
// generation read inside each transaction is the only permission to reuse it.
export class Projection {
  private current?: { token: string; engine: Directory } | undefined;
  private disposed = false;
  connection?: IDBDatabase | undefined;
  disconnect(db: IDBDatabase) {
    db.close();
    if (this.connection === db) {
      this.connection = undefined;
      this.invalidate();
    }
  }
  invalidate() {
    this.current?.engine.free();
    this.current = undefined;
  }
  take(token: string) {
    const hit = this.current;
    this.current = undefined;
    if (!hit) return undefined;
    if (hit.token === token) return hit.engine;
    hit.engine.free();
    return undefined;
  }
  retain(token: string, engine: Directory) {
    this.invalidate();
    if (this.disposed || !this.connection) engine.free();
    else this.current = { token, engine };
  }
  close() {
    this.disposed = true;
    if (this.connection) this.disconnect(this.connection);
    this.invalidate();
  }
}

// Bound pending IndexedDB requests even for a large import. The next page
// is enqueued inside the final success callback, while the transaction lives.
function applyDelta<A>(
  d: Driver<A>,
  initial: Header | undefined,
  meta: Workspace,
  nextRecord: () => ReturnType<Engine["next_record"]>,
  token: string,
  seal: string,
  sizes: Map<string, number> | undefined,
) {
  const store = d.tx.objectStore(records);
  const snapshot = !initial?.seal;
  if (initial && snapshot) store.delete(IDBKeyRange.bound([meta.workspace], [meta.workspace, []]));
  let count = snapshot ? 0 : initial.count;
  let bytes = snapshot ? 0 : initial.bytes;
  let packed = initial?.packed;
  let pending = 0;
  const completed = d.guard(() => {
    if (--pending === 0) page();
  });
  const page = () => {
    const base: Stored[] = [];
    for (let i = 0; i < 128; i++) {
      const record = nextRecord();
      if (!record) break;
      const kind = record.kind();
      const id = record.key();
      const digest = record.digest(meta.workspace);
      const data = record.take();
      const next = { workspace: meta.workspace, kind, id, data, digest };
      if (snapshot && kind === "issue" && data.byteLength <= packedBytes) {
        // snapshot_keys enumerates the immutable BTreeMap in reverse.
        // Each group therefore covers a disjoint ID interval.
        base.push(next);
        bytes += data.byteLength;
        continue;
      }
      pending++;
      if (snapshot) {
        store.add(next).onsuccess = completed;
        count++;
        bytes += data.byteLength;
        continue;
      }
      const key = [meta.workspace, kind, id];
      // Only the physical entry is replaced. A base hit had a verified
      // point miss and therefore contributes zero bytes to the old entry.
      const replace = (size: number) => {
        if (initial.packed && kind === "issue" && !data.byteLength) throw failure("incompatible");
        bytes += data.byteLength - size;
        count += Number(!!data.byteLength) - Number(!!size);
        if (!data.byteLength) store.delete(key).onsuccess = completed;
        else if (!size) store.add(next).onsuccess = completed;
        else store.put(next).onsuccess = completed;
      };
      if (sizes) {
        const location = JSON.stringify([kind, id]);
        const known = sizes.get(location);
        if (known !== undefined) {
          sizes.delete(location);
          replace(known);
          continue;
        }
      }
      const before = store.get(key);
      before.onsuccess = d.guard(() => {
        if (before.result === undefined) return replace(0);
        const old = row(before.result, meta.workspace, version);
        if (!old.digest || !verified(meta.workspace, kind, id, old.data, old.digest))
          throw failure("storage");
        replace(old.data.byteLength);
      });
    }
    if (base.length) {
      if (base.length >= 64) {
        const added = pack(store, meta.workspace, base, completed);
        count += added;
        pending += added;
        packed = true;
      } else {
        for (const item of base) store.add(item).onsuccess = completed;
        count += base.length;
        pending += base.length;
      }
    }
    if (pending) return;
    if (bytes < 1 || count < 1) throw failure("storage");
    if (bytes > workspaceLimit || count > maxRows) throw failure("limit");
    d.tx.objectStore(registry).put({
      ...meta,
      ...(packed ? { packed: true } : {}),
      generation: token,
      format: version,
      bytes,
      count,
      seal,
      addressed: "keys",
    });
  };
  page();
}

export const wasm = <T>(run: () => T): T => {
  try {
    return run();
  } catch (error) {
    if (typeof error === "string" && faultCodes.has(error)) throw failure(error);
    throw error;
  }
};

type HistoryRead = { active: string[]; retained: string[]; issue: string };
function readHistory<A>(
  d: Driver<A>,
  workspace: string,
  engine: Engine,
  index: Directory | undefined,
  read: HistoryRead,
  command: Uint8Array,
  set: (reader: Journal) => void,
  done: (answer: string) => void,
) {
  const drafts = d.tx.objectStore("drafts"),
    store = d.tx.objectStore(records);
  const retained = drafts.get(read.retained);
  const active = drafts.get(read.active);
  active.onsuccess = d.guard(() => {
    const checkpoint: unknown = active.result === undefined ? retained.result : active.result;
    if (
      checkpoint !== undefined &&
      (!(checkpoint instanceof Uint8Array) || checkpoint.length > 512 * 1024)
    )
      throw failure("storage");
    const recent = index?.recent(read.issue);
    const reader = wasm(() => new Journal(command, checkpoint, recent?.[0] === 1));
    set(reader);
    let before: string | undefined;
    function checked(batch: Batch, raw: unknown) {
      const r = row(raw, workspace, version);
      const digest = r.digest;
      if (!digest) throw failure("storage");
      wasm(() => batch.push_verified(workspace, r.kind, r.id, r.data, digest));
      return r.id;
    }
    const history = (raw: unknown) => {
      const page = new Batch();
      try {
        before = checked(page, raw);
      } catch (e) {
        page.free();
        throw e;
      }
      wasm(() => reader.page(page));
    };
    // Keep reads in the same generation as both the checkpoint and issue.
    // Only a group crossing the retained offsets can require a reverse walk.
    const resolve = () => {
      const view = wasm(() => reader.inspect(engine));
      if (view !== undefined) return done(view);
      const wanted = reader.wanted();
      if (!wanted.length) {
        if (!before) throw failure("storage");
        const older = store.openCursor(
          IDBKeyRange.bound([workspace, "history"], [workspace, "history", before], false, true),
          "prev",
        );
        let n = 0;
        older.onsuccess = d.guard(() => {
          const cursor = older.result;
          if (!cursor) {
            reader.exhaust();
            return resolve();
          }
          history(cursor.value);
          if (++n === 16) return resolve();
          cursor.continue();
        });
        return;
      }
      const requests = wanted.flatMap((op) =>
        ["receipt", "event"].map((kind) => store.get([workspace, kind, op])),
      );
      const last = requests.at(-1);
      if (!last) throw failure("storage");
      last.onsuccess = d.guard(() => {
        const events = new Batch();
        try {
          for (const req of requests) if (req.result !== undefined) checked(events, req.result);
        } catch (e) {
          events.free();
          throw e;
        }
        wasm(() => reader.accept(events));
        resolve();
      });
    };
    if (!recent || recent.length < 2) return resolve();
    for (const [i, end] of recent.slice(1).entries()) {
      const request = store.get([workspace, "history", String(end - 1).padStart(20, "0")]);
      request.onsuccess = d.guard(() => {
        history(request.result);
        if (i === recent.length - 2) resolve();
      });
    }
  });
}

export type Job<A> = {
  workspace: string;
  token: string | undefined;
  issuePage?: boolean;
  verify?: boolean;
  sealedExport?: (d: Driver<A>, h: Header) => void;
  remove?: { incarnation: string; head: string };
  browse?: boolean;
  packet?: Uint8Array;
  review?: "copy" | "undo" | "history";
  history?: HistoryRead;
  until: number;
  cache: Projection;
  create?: { incarnation: string; engine: Engine };
  decide: (engine: Engine, meta: Workspace, history?: string) => A;
};

// WASM returns only sanitized protocol error codes. Other JS exceptions
// (including traps) remain defects and abort the entire transaction.
export function execute<A>(job: Job<A>) {
  const { workspace, cache, create } = job;
  return use<A>(cache, job.until, job.token !== undefined, (d) => {
    let engine: Engine | undefined;
    let batch: Batch | undefined;
    let directory: Directory | undefined;
    let journal: Journal | undefined;
    let token: string | undefined;
    d.dispose((committed) => {
      journal?.free();
      batch?.free();
      if (!create) engine?.free();
      if (committed && job.remove) cache.invalidate();
      if (committed && token && directory) cache.retain(token, directory);
      else directory?.free();
      if (committed && token && token === job.token) {
        notify();
      }
    });
    const store = d.tx.objectStore(records);
    const range = IDBKeyRange.bound([workspace], [workspace, []]);
    const pages = d.tx.objectStore(indexStore);
    const blobs = d.tx.objectStore(images);
    // Never share observations across transactions or keep the row bytes.
    const sizes = job.token ? new Map<string, number>() : undefined;
    let previous: Uint8Array | undefined;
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
      const checked = directory;
      if (checked) wasm(() => checked.verify_engine(handle));
      if (job.history && job.packet) {
        if (!prior || job.token) throw failure("internal");
        return readHistory(
          d,
          workspace,
          handle,
          checked,
          job.history,
          job.packet,
          (value) => {
            journal = value;
          },
          (answer) => {
            token = prior.generation;
            d.queue(wasm(() => job.decide(handle, meta, answer)));
          },
        );
      }
      const result = wasm(() => job.decide(handle, meta));
      if (job.remove) {
        if (!prior || !job.token || !job.verify || !handle.removable_sample())
          throw failure("denied");
        if (meta.incarnation !== job.remove.incarnation || before !== job.remove.head)
          throw failure("stale");
        const storeDrafts = d.tx.objectStore("drafts");
        const cursor = storeDrafts.openCursor(range);
        let inspected = 0;
        cursor.onsuccess = d.guard(() => {
          const entry = cursor.result;
          if (entry) {
            const key = entry.key;
            const value: unknown = entry.value;
            if (
              !Array.isArray(key) ||
              (key[1] === "group"
                ? key.length !== 4 || key[2] !== incarnation
                : ++inspected > 64 || key.length !== 3 || key[1] !== incarnation) ||
              !(value instanceof Uint8Array) ||
              value.length > 512 * 1024
            )
              throw failure("storage");
            const issue = key.at(-1);
            if (
              !Schema.is(uuid)(issue) ||
              !wasm(() => settled_draft(value, workspace, incarnation, issue))
            )
              throw failure("conflict");
            entry.continue();
            return;
          }
          storeDrafts.delete(range);
          store.delete(range);
          pages.delete(range);
          blobs.delete(range);
          d.tx.objectStore(registry).delete(workspace);
          token = job.token;
          d.queue(result);
        });
        return;
      }
      if (!prior || handle.head() !== before) {
        const generation = job.token;
        if (!generation) throw failure("internal");
        token = generation;
        const snapshot = !prior?.seal;
        const rows = wasm(() => handle.write_batch(snapshot));
        batch = rows;
        const index = directory ?? new Directory();
        directory = index;
        if (prior && prior.addressed !== "keys") pages.delete(range);
        if (!prior?.addressed) {
          blobs.delete(range);
          index.rewrite();
        }
        wasm(() => index.update(handle, rows));
        const dirty = wasm(() => index.changes());
        try {
          const next = wasm(() => index.addresses());
          for (let page = dirty.pop(); page; page = dirty.pop()) {
            const key = page.key();
            const slot = Number(key);
            const bytes = page.take();
            if (prior?.addressed) {
              if (!previous) throw failure("storage");
              const old = address(previous, slot);
              const location = [workspace, key, hex(old)];
              const read = blobs.get(location);
              read.onsuccess = d.guard(() => {
                const value: unknown = read.result;
                if (
                  !(value instanceof Uint8Array) ||
                  value.byteLength > transferLimit ||
                  !checked_page(value, old)
                )
                  throw failure("storage");
              });
              blobs.delete(location);
            }
            const digest = address(next, slot);
            blobs.add(bytes, [workspace, key, hex(digest)]);
          }
        } finally {
          dirty.free();
        }
        const head = handle.head();
        const seal = wasm(() => hex(index.root(workspace, generation, head)));
        applyDelta(
          d,
          prior,
          { ...meta, head, name: handle.name(), sample: handle.is_sample() },
          () => wasm(() => handle.next_record(rows)),
          generation,
          seal,
          sizes,
        );
      } else token = prior.generation;
      d.queue(result);
    };
    const read = d.tx.objectStore(registry).get(workspace);
    // Queue the cardinality check with the header in the same snapshot.
    const measured = create || job.sealedExport ? undefined : store.count(range);
    read.onsuccess = d.guard(() => {
      if (create) {
        if (read.result !== undefined) throw failure("denied");
        ready(create.engine);
        return;
      }
      if (read.result === undefined) throw failure("absent");
      const h = header(read.result);
      if (h.workspace !== workspace) throw failure("storage");
      if (h.seal && job.sealedExport) {
        if (!h.packed && h.bytes > transferLimit) throw failure("limit");
        return job.sealedExport(d, h);
      }
      const packet = job.packet;
      const indexed =
        !job.verify && h.format === version && h.seal !== undefined && packet !== undefined;
      const browse = job.browse && h.format === version;
      if (!h.packed) {
        const hidden = store.getKey(above(workspace, "base"));
        hidden.onsuccess = d.guard(() => {
          if (hidden.result !== undefined) throw failure("storage");
        });
      }
      const physical = measured ?? store.count(range);
      physical.onsuccess = d.guard(() => {
        if (physical.result !== h.count) throw failure("storage");
      });
      // A sealed export rebuilds the commitment directly from the source
      // records above. Damage to the derived images alone cannot block it.
      if (h.seal && !job.verify) {
        const hit = cache.take(h.generation);
        const index = hit ?? new Directory();
        directory = index;
        // A compact, ordered manifest is the durable index. Its root is bound
        // to this generation. Cache images only supply bytes at a checked
        // address. Never use a decoded page before verification or reuse
        // a prior generation on an abort.
        const manifest = () => {
          if (wasm(() => hex(index.root(workspace, h.generation, h.head))) !== h.seal)
            throw failure("storage");
          if (!hit || job.token) previous = wasm(() => index.addresses());
        };
        if (!hit || job.token) {
          // The ordered image keys are the manifest. The old addressed
          // format has a second copy. Check both until a real edit commits.
          const source = h.addressed ? blobs : pages;
          const keys = source.getAllKeys(range, shards + 1);
          const legacy = h.addressed === true;
          const mirror = legacy ? pages.getAllKeys(range, shards + 1) : undefined;
          const rows = legacy ? pages.getAll(range, shards + 1) : undefined;
          const validate = () => {
            manifest();
            const table = previous;
            if (
              !table ||
              keys.result.length !== shards ||
              (legacy && (rows?.result.length !== shards || mirror?.result.length !== shards))
            )
              throw failure("storage");
            for (const [i, key] of keys.result.entries()) {
              if (
                !Array.isArray(key) ||
                key.length !== (h.addressed ? 3 : 2) ||
                key[0] !== workspace ||
                key[1] !== shard(i)
              )
                throw failure("storage");
              if (h.addressed && key[2] !== hex(address(table, i))) throw failure("storage");
              if (!rows || !mirror) continue;
              const stored: unknown = rows.result[i];
              const position = mirror.result[i];
              if (
                !(stored instanceof Uint8Array) ||
                stored.length !== 32 ||
                !Array.isArray(position) ||
                position.length !== 2 ||
                position[0] !== workspace ||
                position[1] !== key[1] ||
                hex(stored) !== key[2]
              )
                throw failure("storage");
            }
          };
          if (hit && h.addressed) {
            (rows ?? keys).onsuccess = d.guard(validate);
          } else {
            // Read the legacy flat directory until a successful edit converts
            // it atomically. Cold readers authenticate every page in order.
            const group = 8;
            for (let start = 0; start < shards; start += group) {
              const part = IDBKeyRange.bound(
                [workspace, shard(start)],
                [workspace, shard(start + group - 1), []],
              );
              const chunks = source.getAll(part, group + 1);
              chunks.onsuccess = d.guard(() => {
                if (chunks.result.length !== group) throw failure("storage");
                for (const [i, data] of chunks.result.entries()) {
                  if (!(data instanceof Uint8Array) || data.length > transferLimit)
                    throw failure("storage");
                  wasm(() => (hit ? index.verify_page(start + i, data) : index.load(data)));
                }
                if (start + group === shards) validate();
              });
            }
          }
        } else manifest();
      }
      // Imported issues have an immutable base plus sparse edits. For page
      // reads, inspect at most one window of override keys alongside the
      // header rows. Only a complete set proves absence. A dense overlay
      // falls back to exact reads. Never retain this set across transactions.
      let overrides: Set<string> | undefined;
      if (indexed && h.packed && job.issuePage) {
        const edits = store.getAllKeys(above(workspace, "issue"), 65);
        edits.onsuccess = d.guard(() => {
          if (edits.result.length > 64) return;
          overrides = new Set(
            edits.result.map((key) => {
              if (!Array.isArray(key) || key.length !== 3 || typeof key[2] !== "string")
                throw failure("storage");
              return key[2];
            }),
          );
        });
      }
      const history =
        indexed || browse
          ? store.openCursor(
              IDBKeyRange.bound([workspace, "history"], [workspace, "history", []]),
              "prev",
            )
          : undefined;
      const changes = () => {
        if (!history?.result) return 0;
        const tail = row(history.result.value, workspace, h.format);
        const digest = tail.digest;
        if (tail.kind !== "history" || !digest) throw failure("storage");
        return wasm(() => history_length(workspace, tail.id, tail.data, digest));
      };
      const load = (partial: boolean, plan: boolean) => {
        if (!partial && h.bytes > transferLimit) throw failure("limit");
        const from = partial ? [workspace, plan ? "local" : "issue"] : [workspace];
        const to = partial ? [workspace, "person", []] : [workspace, []];
        const loading = new Batch();
        batch = loading;
        let count = 0;
        let bytes = 0;
        const push = (entry: unknown, logical = false) => {
          const item = row(entry, workspace, h.format);
          if (!logical) {
            bytes += item.data.byteLength;
            if (++count > h.count || bytes > h.bytes) throw failure("storage");
          }
          wasm(() =>
            item.digest
              ? loading.push_verified(workspace, item.kind, item.id, item.data, item.digest)
              : loading.push(item.kind, item.id, item.data),
          );
          if (plan && item.digest && sizes)
            sizes.set(JSON.stringify([item.kind, item.id]), logical ? 0 : item.data.byteLength);
          return [workspace, item.kind, item.id];
        };
        const complete = () => {
          const index = directory;
          if (!plan || !index || !packet) {
            if (!partial && (count !== h.count || bytes !== h.bytes)) throw failure("storage");
            const len = partial ? changes() : 0;
            batch = undefined;
            ready(
              wasm(() =>
                partial
                  ? loading.browse(workspace, h.incarnation, h.head, len)
                  : loading.hydrate(workspace, h.incarnation, h.head),
              ),
              h,
            );
            return;
          }
          const encoded = wasm(() =>
            job.review ? index.review(loading, job.review, packet) : index.prepare(loading, packet),
          );
          if (encoded === undefined) {
            loading.free();
            batch = undefined;
            load(!!browse, false);
            return;
          }
          let keys: [string, string][] = JSON.parse(encoded);
          let follow = job.review === "undo";
          const len = changes();
          const finish = () => {
            batch = undefined;
            ready(
              wasm(() => index.open(loading, len)),
              h,
            );
          };
          const start = index.history_start();
          const limit = index.history_limit();
          if (start !== undefined && limit && start < len) {
            // One packed page can satisfy a whole logical window. Read
            // only the first covering page, then bounded groups for a
            // tail of individual commits. Rust checks every position.
            const stop = Math.min(start + limit, len);
            const read = (from: number) => {
              const pages = store.getAll(
                IDBKeyRange.bound(
                  [workspace, "history", String(from).padStart(20, "0")],
                  [workspace, "history", []],
                ),
                from === start ? 1 : Math.min(16, stop - from),
              );
              pages.onsuccess = d.guard(() => {
                let next = from;
                for (const entry of pages.result) {
                  const [, kind, id] = push(entry);
                  if (kind !== "history" || !id || !/^\d{20}$/.test(id)) throw failure("storage");
                  next = Number(id) + 1;
                  if (next >= stop) break;
                }
                if (next <= from || next > len) throw failure("storage");
                if (next < stop) return read(next);
                finish();
              });
            };
            read(start);
            return;
          }
          const assignments = (after?: string) => {
            issuePage(d, workspace, after, (input) => {
              if (!input.length) throw failure("storage");
              const values = new Batch();
              let last: string | undefined;
              try {
                for (const record of input) {
                  const r = row(record, workspace, h.format);
                  const digest = r.digest;
                  if (!digest || r.kind !== "issue") throw failure("storage");
                  last = r.id;
                  wasm(() => values.push_verified(workspace, r.kind, r.id, r.data, digest));
                }
              } catch (e) {
                values.free();
                throw e;
              }
              if (wasm(() => index.assignments(loading, values))) return finish();
              assignments(last);
            });
          };
          let next = 0;
          const group = () => {
            if (next) wasm(() => index.reduce(loading));
            let pending = 0;
            // Point requests and base page reads complete in different
            // orders. Always feed Wasm in its original plan order.
            const found: { row: unknown; logical: boolean }[] = [];
            const missing: { id: string; slot: number }[] = [];
            const fill = () => {
              const first = missing[0];
              if (first === undefined) {
                if (pending) return;
                for (const item of found) if (item) push(item.row, item.logical);
                return group();
              }
              const base = store.get(above(workspace, "base", first.id, false));
              base.onsuccess = d.guard(() => {
                const page = base.result === undefined ? undefined : block(base.result, workspace);
                while (missing.length) {
                  const need = missing[0];
                  if (!need || (page && need.id > page.last)) break;
                  const { id, slot } = need;
                  missing.shift();
                  const value = page?.rows.get(id);
                  if (value !== undefined) found[slot] = { row: value, logical: true };
                  else if (index.required("issue", id)) throw failure("storage");
                }
                fill();
              });
            };
            const completeGroup = () => {
              missing.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
              fill();
            };
            for (let slot = 0; next < keys.length && slot < 64; slot++) {
              const [kind, id] = keys[next++] as [string, string];
              if (overrides && kind === "issue" && !overrides.has(id)) {
                missing.push({ id, slot });
                continue;
              }
              const get = store.get([workspace, kind, id]);
              pending++;
              get.onsuccess = d.guard(() => {
                if (get.result !== undefined) found[slot] = { row: get.result, logical: false };
                else if (h.packed && kind === "issue") {
                  // A key observed in this snapshot cannot disappear.
                  if (overrides) throw failure("storage");
                  missing.push({ id, slot });
                } else if (index.required(kind, id)) throw failure("storage");
                if (--pending === 0 && (!overrides || !missing.length)) completeGroup();
              });
            }
            // A complete overlay already identifies every base read. Queue
            // the first page with the point requests in this transaction.
            // Dense overlays discover missing keys in the callbacks instead.
            if (missing.length) return completeGroup();
            if (pending) return;
            if (index.needs_assignments()) return assignments();
            if (!follow) return finish();
            follow = false;
            const more = wasm(() => index.witnesses(loading));
            if (more === undefined) {
              loading.free();
              batch = undefined;
              load(false, false);
              return;
            }
            keys = JSON.parse(more);
            next = 0;
            group();
          };
          group();
        };
        const merged = (after?: string) => {
          issuePage(d, workspace, after, (rows, n, size, last) => {
            count += n;
            bytes += size;
            if (count > h.count || bytes > h.bytes) throw failure("storage");
            for (const raw of rows) push(raw, true);
            if (last !== undefined) return merged(last);
            complete();
          });
        };
        const page = (after?: string[]) => {
          const get = store.getAll(
            IDBKeyRange.bound(
              after ?? (h.packed && !partial ? [workspace, "comment"] : from),
              to,
              !!after,
            ),
            128,
          );
          get.onsuccess = d.guard(() => {
            let last: string[] | undefined;
            for (const entry of get.result) {
              if (h.packed && !plan && entry?.kind === "issue")
                last = [workspace, "issue", row(entry, workspace, h.format).id];
              else last = push(entry);
            }
            if (get.result.length === 128) page(last);
            else if (h.packed && !plan) merged();
            else complete();
          });
        };
        page();
      };
      load(!!(indexed || browse), indexed);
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

export function notify() {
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
