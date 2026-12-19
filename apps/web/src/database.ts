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
const databaseVersion = 4;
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
  addressed: Schema.optionalKey(Schema.Literal(true)),
  count: Schema.Int,
  seal: Schema.optionalKey(Schema.String.check(Schema.isPattern(/^[a-f0-9]{64}$/))),
});
export type Header = typeof headerShape.Type;
export type Workspace = Omit<
  Header,
  "generation" | "format" | "bytes" | "count" | "seal" | "addressed"
>;

export function header(value: unknown): Header {
  if (
    !Schema.is(headerShape)(value) ||
    (value.addressed && !value.seal) ||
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
) {
  const store = d.tx.objectStore(records);
  const snapshot = !initial?.seal;
  if (initial && snapshot) store.delete(IDBKeyRange.bound([meta.workspace], [meta.workspace, []]));
  let count = snapshot ? 0 : initial.count;
  let bytes = snapshot ? 0 : initial.bytes;
  let pending = 0;
  const completed = d.guard(() => {
    if (--pending === 0) page();
  });
  const page = () => {
    for (let i = 0; i < 128; i++) {
      const record = nextRecord();
      if (!record) break;
      const kind = record.kind();
      const id = record.key();
      const digest = record.digest(meta.workspace);
      const data = record.take();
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
    d.tx
      .objectStore(registry)
      .put({ ...meta, generation: token, format: version, bytes, count, seal, addressed: true });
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
        if (!prior?.addressed) {
          pages.delete(range);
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
            pages.put(digest, [workspace, key]);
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
        );
      } else token = prior.generation;
      d.queue(result);
    };
    const read = d.tx.objectStore(registry).get(workspace);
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
        if (h.bytes > transferLimit) throw failure("limit");
        return job.sealedExport(d, h);
      }
      const packet = job.packet;
      const indexed =
        !job.verify && h.format === version && h.seal !== undefined && packet !== undefined;
      const browse = job.browse && h.format === version;
      const physical = store.count(range);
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
          const keys = pages.getAllKeys(range, shards + 1);
          const payloads = h.addressed ? blobs.getAllKeys(range, shards + 1) : undefined;
          const rows = h.addressed ? pages.getAll(range, shards + 1) : undefined;
          const validate = () => {
            manifest();
            const table = previous;
            if (!table || keys.result.length !== shards) throw failure("storage");
            if (
              h.addressed &&
              (rows?.result.length !== shards || payloads?.result.length !== shards)
            )
              throw failure("storage");
            for (const [i, key] of keys.result.entries()) {
              if (
                !Array.isArray(key) ||
                key.length !== 2 ||
                key[0] !== workspace ||
                key[1] !== shard(i)
              )
                throw failure("storage");
              if (!rows || !payloads) continue;
              const stored: unknown = rows.result[i];
              const position = payloads.result[i];
              if (
                !(stored instanceof Uint8Array) ||
                stored.length !== 32 ||
                !Array.isArray(position) ||
                position.length !== 3 ||
                position[0] !== workspace ||
                position[1] !== key[1] ||
                position[2] !== hex(stored) ||
                !stored.every((value, j) => value === table[32 * i + j])
              )
                throw failure("storage");
            }
          };
          if (hit && rows) {
            rows.onsuccess = d.guard(validate);
          } else {
            // Read the legacy flat directory until a successful edit converts
            // it atomically. Cold readers authenticate every page in order.
            const group = 8;
            for (let start = 0; start < shards; start += group) {
              const part = IDBKeyRange.bound(
                [workspace, shard(start)],
                [workspace, shard(start + group - 1), []],
              );
              const chunks = (h.addressed ? blobs : pages).getAll(part, group + 1);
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
        const push = (entry: unknown) => {
          const item = row(entry, workspace, h.format);
          bytes += item.data.byteLength;
          if (++count > h.count || bytes > h.bytes) throw failure("storage");
          wasm(() =>
            item.digest
              ? loading.push_verified(workspace, item.kind, item.id, item.data, item.digest)
              : loading.push(item.kind, item.id, item.data),
          );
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
            const pages = store.getAll(
              IDBKeyRange.bound(
                [workspace, "history", start.toString().padStart(20, "0")],
                [workspace, "history", []],
              ),
              limit,
            );
            pages.onsuccess = d.guard(() => {
              for (const entry of pages.result) push(entry);
              finish();
            });
            return;
          }
          const assignments = (after?: string) => {
            const input = store.getAll(
              IDBKeyRange.bound(
                after ? [workspace, "issue", after] : [workspace, "issue"],
                [workspace, "issue", []],
                after !== undefined,
              ),
              128,
            );
            input.onsuccess = d.guard(() => {
              if (!input.result.length) throw failure("storage");
              const values = new Batch();
              let last: string | undefined;
              try {
                for (const record of input.result) {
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
            while (next < keys.length && pending < 64) {
              const [kind, id] = keys[next++] as [string, string];
              const get = store.get([workspace, kind, id]);
              pending++;
              get.onsuccess = d.guard(() => {
                if (get.result !== undefined) push(get.result);
                else if (index.required(kind, id)) throw failure("storage");
                if (--pending === 0) group();
              });
            }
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
        const page = (after?: string[]) => {
          const get = store.getAll(IDBKeyRange.bound(after ?? from, to, !!after), 128);
          get.onsuccess = d.guard(() => {
            let last: string[] | undefined;
            for (const entry of get.result) last = push(entry);
            if (get.result.length === 128) page(last);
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
