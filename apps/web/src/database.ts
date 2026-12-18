import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Schema from "effect/Schema";
import { Batch, type Engine, history_length, verified } from "../gen/formola_web.js";
import { faultCodes } from "../gen/version";
import { failure, HostError, maxRows, Platform, uuid, workspaceLimit } from "./boundary";

const databaseName = "formola-local";
const version = 2;
const registry = "workspaces";
const records = "records";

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

function open(factory: IDBFactory | undefined, cache: Projection) {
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
      request = factory.open(databaseName, version);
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
) {
  return Effect.callback<A, HostError>((resume, signal) => {
    let tx: IDBTransaction;
    try {
      tx = write
        ? db.transaction([registry, records], "readwrite", { durability: "strict" })
        : db.transaction([registry, records], "readonly");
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
    this.current?.engine.free();
    if (this.disposed) engine.free();
    else this.current = { token, engine };
  }
  close() {
    this.disposed = true;
    if (this.connection) this.disconnect(this.connection);
    this.current?.engine.free();
    this.current = undefined;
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
    let batch: Batch | undefined;
    let token: string | undefined;
    d.dispose((committed) => {
      batch?.free();
      if (engine && committed && token) {
        cache.retain(token, engine);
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
        applyDelta(
          d,
          prior,
          { ...meta, head: handle.head(), name: handle.name(), sample: handle.is_sample() },
          batch,
          job.token,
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
      const browse = job.browse && h.format === version;
      const hit = cache.take(h.generation);
      if (hit && (job.verify || h.format === 1 || (!browse && hit.partial()))) hit.free();
      else if (hit) engine = hit;
      // Recheck physical existence in the same transaction even when this
      // client has the generation or needs only a subset of its records.
      if (engine || browse) {
        const stored = store.count(IDBKeyRange.bound([workspace], [workspace, []]));
        stored.onsuccess = d.guard(() => {
          if (stored.result !== h.count) throw failure("storage");
          if (engine) ready(engine, h);
        });
        if (engine) return;
      }
      // Only the issue, local and person keys lie in this lexical range.
      // The shared Rust projection owns filtering, plans, counts and cursors.
      const from = browse ? [workspace, "issue"] : [workspace];
      const to = browse ? [workspace, "person", []] : [workspace, []];
      const history = browse
        ? store.openCursor(
            IDBKeyRange.bound([workspace, "history"], [workspace, "history", []]),
            "prev",
          )
        : undefined;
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
          let changes = 0;
          // History pages are keyed by their last logical position. Verify
          // the tail before deriving a cursor, including a single-row delta.
          if (history?.result) {
            const tail = row(history.result.value, workspace, h.format);
            const digest = tail.digest;
            if (tail.kind !== "history" || !digest) throw failure("storage");
            changes = wasm(() => history_length(workspace, tail.id, tail.data, digest));
          }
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
