import * as Effect from "effect/Effect";
import * as Schema from "effect/Schema";
import { Batch, Inspection, Restore } from "../gen/formola_web.js";
import {
  deadline,
  failure,
  type HostError,
  maxRows,
  Platform,
  strict,
  transferLimit,
  uuid,
  workspaceLimit,
} from "./boundary";
import {
  address,
  type Driver,
  execute,
  type Header,
  header,
  hex,
  images,
  indexStore,
  info,
  issuePage,
  notify,
  open,
  type Projection,
  pack,
  packedBytes,
  records,
  registry,
  row,
  storageFailure,
  transaction,
  version,
  type Workspace,
  wasm,
} from "./database";

// Maintenance has its own cancellable scope. It never extends the wire timeout.
const maintenanceMs = 15 * 60 * 1000;
const chunk = 1024 * 1024;
const incoming = "imports";
const stores = [registry, records, incoming, indexStore, images];
const range = (id: string) => IDBKeyRange.bound([id], [id, []]);
type Fresh = {
  workspace: string;
  incarnation: string;
  person: string;
  device: string;
  suffix: string;
};
type Stage = { packed: boolean; fresh: Fresh; bytes: number; count: number; generation: string };
type Transfer = {
  resume?: ((next: Driver<Output>) => void) | undefined;
  release?: () => void;
};
type Mode =
  | { stage: Stage }
  | { repair: true; compact: boolean }
  | { export: true; bounded?: true; transfer?: Transfer };

function reset(db: IDBDatabase, workspace?: string) {
  return transaction<void>(
    db,
    performance.now() + 30_000,
    true,
    ({ tx, guard, queue }) => {
      const slots = tx.objectStore(incoming);
      const get = slots.get(0);
      const finish = () => {
        if (workspace) slots.add(workspace, 0);
        queue(undefined);
      };
      get.onsuccess = guard(() => {
        const key: unknown = get.result;
        if (key === undefined) return finish();
        if (!Schema.is(uuid)(key)) throw failure("storage");
        const exists = tx.objectStore(registry).getKey(key);
        exists.onsuccess = guard(() => {
          // Never delete data from an installed workspace, even if a marker was damaged.
          if (exists.result !== undefined) throw failure("storage");
          tx.objectStore(records).delete(range(key));
          slots.delete(0);
          finish();
        });
      });
    },
    [registry, records, incoming],
  );
}

// Only one importer owns this origin's unpublished rows. Termination releases
// the browser lock and leaves a durable marker for the next import to reclaim.
const exclusive = Effect.acquireRelease(
  Effect.callback<() => void, HostError>((resume, signal) => {
    if (!navigator.locks) {
      resume(Effect.fail(failure("unavailable")));
      return;
    }
    const lease = Promise.withResolvers<void>();
    navigator.locks
      .request("formola-import", { ifAvailable: true }, (lock) => {
        if (!lock) {
          resume(Effect.fail(failure("busy")));
          return;
        }
        if (signal.aborted) return;
        resume(Effect.succeed(lease.resolve));
        return lease.promise;
      })
      .catch(() => resume(Effect.fail(failure("unavailable"))));
    return Effect.sync(() => lease.resolve());
  }),
  (release) => Effect.sync(release),
);

function append(db: IDBDatabase, stage: Stage, decoder: Restore, bytes: Uint8Array, until: number) {
  const workspace = stage.fresh.workspace;
  return transaction<void>(
    db,
    until,
    true,
    ({ tx, guard, queue, dispose }) => {
      const check = tx.objectStore(registry).getKey(workspace);
      check.onsuccess = guard(() => {
        if (check.result !== undefined) throw failure("denied");
        const batch = wasm(() => decoder.feed(bytes));
        dispose(() => batch.free());
        const store = tx.objectStore(records);
        const base: Parameters<typeof pack>[2] = [];
        for (let r = batch.pop(); r; r = batch.pop()) {
          const kind = r.kind(),
            id = r.key(),
            digest = r.digest(workspace),
            data = r.take();
          stage.bytes += data.byteLength;
          if (stage.bytes > workspaceLimit) throw failure("limit");
          const next = { workspace, kind, id, digest, data };
          if (kind === "issue" && data.length <= packedBytes) base.push(next);
          else {
            stage.count++;
            store.add(next);
          }
        }
        stage.count += pack(store, workspace, base);
        if (stage.count > maxRows) throw failure("limit");
        queue(undefined);
      });
    },
    [records, registry],
  );
}

export function restore(cache: Projection, input: Blob, allocate: (crypto: Crypto) => Fresh) {
  return deadline(
    Effect.scoped(
      Effect.gen(function* () {
        if (!(input instanceof Blob) || !input.size) return yield* failure("invalid");
        if (input.size > workspaceLimit) return yield* failure("limit");
        yield* exclusive;
        const host = yield* Platform;
        const db = yield* open(host.database, cache);
        const fresh = allocate(host.crypto);
        const { workspace, person, device, incarnation, suffix } = fresh;
        const stage = {
          packed: true,
          fresh,
          bytes: 0,
          count: 0,
          generation: host.crypto.randomUUID(),
        };
        const until = performance.now() + maintenanceMs;
        yield* reset(db, workspace);
        return yield* Effect.gen(function* () {
          let consumed = false;
          const decoder = yield* Effect.acquireRelease(
            Effect.sync(
              () =>
                new Restore(
                  workspace,
                  person,
                  device,
                  incarnation,
                  suffix,
                  BigInt(Math.floor(Date.now() / 1000)),
                ),
            ),
            (reader) =>
              Effect.sync(() => {
                if (!consumed) reader.free();
              }),
          );
          for (let start = 0; start < input.size; start += chunk) {
            const data = yield* Effect.tryPromise({
              try: () => input.slice(start, start + chunk).arrayBuffer(),
              catch: () => failure("storage"),
            });
            if (data.byteLength !== Math.min(chunk, input.size - start))
              return yield* failure("storage");
            yield* append(db, stage, decoder, new Uint8Array(data), until);
          }
          const result = yield* scan(db, cache, workspace, { stage }, until, () => {
            consumed = true;
            decoder.finish();
          });
          if (result instanceof Blob || Array.isArray(result)) return yield* failure("internal");
          return result;
        }).pipe(Effect.onError(() => reset(db).pipe(Effect.ignore)));
      }),
    ),
    maintenanceMs,
  );
}

export function archive(cache: Projection, workspace: string, repair: boolean | "compact") {
  return deadline(
    Effect.gen(function* () {
      yield* strict(uuid, workspace);
      const host = yield* Platform;
      const db = yield* open(host.database, cache);
      const result = yield* scan(
        db,
        cache,
        workspace,
        repair ? { repair: true, compact: repair === "compact" } : { export: true },
        performance.now() + maintenanceMs,
      );
      if (Array.isArray(result)) return yield* failure("internal");
      return result;
    }),
    maintenanceMs,
  );
}

type Output = Blob | Workspace | Uint8Array<ArrayBuffer>[];

// Both export contracts verify the same generation seal against physical
// records. Only a legacy unsealed workspace needs full-state hydration.
export function boundedExport(cache: Projection, workspace: string) {
  return Effect.gen(function* () {
    yield* strict(uuid, workspace);
    const result = yield* execute<Output>({
      workspace,
      cache,
      token: undefined,
      until: performance.now() + 30_000,
      verify: true,
      sealedExport: (d, h) => audit(d, cache, workspace, { export: true, bounded: true }, h),
      decide: (engine) => new Blob([engine.export_jsonl() as Uint8Array<ArrayBuffer>]),
    });
    if (!(result instanceof Blob)) return yield* failure("internal");
    if (result.size > transferLimit) return yield* failure("limit");
    const buffer = yield* Effect.tryPromise({
      try: () => result.arrayBuffer(),
      catch: () => failure("storage"),
    });
    if (buffer.byteLength !== result.size) return yield* failure("storage");
    return new Uint8Array(buffer);
  });
}

function scan(
  db: IDBDatabase,
  cache: Projection,
  workspace: string,
  mode: Mode,
  until: number,
  finish?: () => void,
) {
  return transaction<Output>(
    db,
    until,
    !("export" in mode),
    (d) => {
      const catalog = d.tx.objectStore(registry);
      const get = catalog.get(workspace);
      get.onsuccess = d.guard(() => {
        wasm(() => finish?.());
        if ("stage" in mode) {
          if (get.result !== undefined) throw failure("denied");
          const marker = d.tx.objectStore(incoming).get(0);
          marker.onsuccess = d.guard(() => {
            if (marker.result !== workspace) throw failure("storage");
            audit(d, cache, workspace, mode, mode.stage);
          });
          return;
        }
        if (get.result === undefined) throw failure("absent");
        const h = header(get.result);
        if (h.workspace !== workspace || h.format !== version) throw failure("storage");
        audit(d, cache, workspace, mode, h);
      });
    },
    stores,
  );
}

// A file destination stages unpublished bytes in the browser's own swap
// file. Wait for each write before continuing at the same generation. No
// async I/O runs inside an IndexedDB transaction. Only close publishes.
export function writeArchive(cache: Projection, workspace: string, target: FileSystemFileHandle) {
  return deadline(
    Effect.scoped(
      Effect.gen(function* () {
        yield* strict(uuid, workspace);
        if (
          typeof FileSystemFileHandle === "undefined" ||
          !(target instanceof FileSystemFileHandle)
        )
          return yield* failure("unavailable");
        const host = yield* Platform;
        const db = yield* open(host.database, cache);
        const until = performance.now() + maintenanceMs;
        let published = false;
        // Web IDL ignores unknown dictionary entries. An old implementation
        // must never silently fall back to parallel last-writer-wins mode.
        let supported = false;
        const options = {
          keepExistingData: false,
          get mode() {
            supported = true;
            return "exclusive" as const;
          },
        };
        const writer = yield* Effect.acquireRelease(
          Effect.tryPromise({ try: () => target.createWritable(options), catch: storageFailure }),
          (file) =>
            published ? Effect.void : Effect.promise(() => file.abort().catch(() => undefined)),
        );
        if (!supported) return yield* failure("unavailable");
        const checkEmpty = Effect.gen(function* () {
          const existing = yield* Effect.tryPromise({
            try: () => target.getFile(),
            catch: storageFailure,
          });
          if (existing.size) return yield* failure("conflict");
        });
        yield* checkEmpty;
        const transfer: Transfer = {};
        yield* Effect.addFinalizer(() => Effect.sync(() => transfer.release?.()));
        let part = yield* scan(db, cache, workspace, { export: true, transfer }, until);
        let size = 0;
        for (;;) {
          if (!Array.isArray(part)) return yield* failure("internal");
          for (const bytes of part) {
            yield* Effect.tryPromise({ try: () => writer.write(bytes), catch: storageFailure });
            size += bytes.byteLength;
          }
          const resume = transfer.resume;
          if (!resume) break;
          transfer.resume = undefined;
          part = yield* transaction<Output>(db, until, false, resume, [registry, records]);
        }
        yield* checkEmpty;
        yield* Effect.tryPromise({
          try: () => writer.close(),
          catch: () => failure("storage", true),
        });
        published = true;
        const saved = yield* Effect.tryPromise({
          try: () => target.getFile(),
          catch: () => failure("storage", true),
        });
        if (saved.size !== size) return yield* failure("storage", true);
        return size;
      }),
    ),
    maintenanceMs,
  );
}

// Registration and Blob export use one immutable snapshot. The file path
// may yield after complete verified batches and checks identity on resume.
// The entire export must match the original row count, byte count and seal.
function audit(
  d: Driver<Output>,
  cache: Projection,
  workspace: string,
  mode: Mode,
  h: Header | Stage,
) {
  cache.invalidate();
  const transfer = "export" in mode ? mode.transfer : undefined;
  let driver = d;
  const check = d.tx.objectStore(records).count(range(workspace));
  check.onsuccess = d.guard(() => {
    if (check.result !== h.count) throw failure("storage");
  });
  let meta: Batch | undefined = new Batch();
  let first: Batch | undefined = new Batch();
  let inspect: Inspection | undefined;
  const chunks: Blob[] = [];
  // Wasm-bindgen already copied these into owned ArrayBuffers. File
  // output must not pin another set of browser-process Blob allocations.
  const buffers: Uint8Array<ArrayBuffer>[] = [];
  let buffered = 0;
  let emitted = 0;
  const emit = (buffer: Uint8Array) => {
    buffered += buffer.length;
    emitted += buffer.length;
    if ("export" in mode && mode.bounded && emitted > transferLimit) throw failure("limit");
    if (!buffer.length) return;
    if (transfer) buffers.push(buffer as Uint8Array<ArrayBuffer>);
    else chunks.push(new Blob([buffer as Uint8Array<ArrayBuffer>]));
  };
  const release = () => {
    meta?.free();
    first?.free();
    inspect?.free();
  };
  if (transfer) transfer.release = release;
  else
    d.dispose((ok) => {
      release();
      if (ok && !("export" in mode)) {
        cache.invalidate();
        notify();
      }
    });
  let count = 0,
    bytes = 0,
    superseded = 0,
    keyDelta = 0;
  const compact = "repair" in mode && mode.compact;
  // The two audit passes visit the same logical sequence. Only explicit
  // maintenance repacks each fully consumed interval in the second pass.
  // Later ranges exclude earlier outputs. A failed final seal aborts all
  // changes, including ranges already replaced.
  if (compact && !h.packed) {
    const hidden = d.tx
      .objectStore(records)
      .getKey(IDBKeyRange.bound([workspace, "base"], [workspace, "base", []]));
    hidden.onsuccess = d.guard(() => {
      if (hidden.result !== undefined) throw failure("storage");
    });
  }
  const read = (
    kinds: string[],
    visitor: (rows: Batch) => void,
    done: () => void,
    initial?: Batch,
    one = false,
  ) => {
    const visit = (last?: string) => {
      const kind = kinds[0];
      if (!kind) return done();
      if (transfer && buffered >= 4 * chunk) {
        buffered = 0;
        transfer.resume = (next) => {
          driver = next;
          const get = next.tx.objectStore(registry).get(workspace);
          get.onsuccess = next.guard(() => {
            if (
              get.result === undefined ||
              JSON.stringify(header(get.result)) !== JSON.stringify(h)
            )
              throw failure("stale");
            visit(last);
          });
        };
        driver.queue(buffers.splice(0));
        return;
      }
      if (kind === "issue" && (h.packed || compact)) {
        issuePage(driver, workspace, last, (rows, keys, size, next) => {
          const batch = new Batch();
          const current: Parameters<typeof pack>[2] = [];
          let live = 0;
          try {
            for (const raw of rows) {
              const r = row(raw, workspace, version);
              const digest = r.digest;
              if (!digest || r.kind !== kind) throw failure("storage");
              live += r.data.length;
              if (compact && visitor === consume)
                current.push({ workspace, kind, id: r.id, digest, data: r.data });
              wasm(() => batch.push_verified(workspace, kind, r.id, r.data, digest));
            }
          } catch (e) {
            batch.free();
            throw e;
          }
          if (visitor === consume) {
            count += keys;
            bytes += size;
            superseded += size - live;
          }
          wasm(() => visitor(batch));
          if (current.length) {
            const store = driver.tx.objectStore(records);
            for (const type of ["base", "issue"]) {
              store.delete(
                IDBKeyRange.bound(
                  last === undefined ? [workspace, type] : [workspace, type, last],
                  [workspace, type, next ?? []],
                  last !== undefined,
                ),
              );
            }
            const small = current.filter((r) => r.data.length <= packedBytes);
            for (const item of current) if (item.data.length > packedBytes) store.add(item);
            keyDelta += pack(store, workspace, small) + current.length - small.length - keys;
          }
          if (next !== undefined) return visit(next);
          kinds.shift();
          visit();
        });
        return;
      }
      const limit = one ? 1 : kind === "history" ? 4 : 128;
      const req = driver.tx
        .objectStore(records)
        .getAll(
          IDBKeyRange.bound(
            last === undefined ? [workspace, kind] : [workspace, kind, last],
            [workspace, kind, []],
            last !== undefined,
          ),
          limit,
        );
      req.onsuccess = driver.guard(() => {
        const group = initial ?? new Batch();
        let id: string | undefined;
        try {
          for (const raw of req.result) {
            const r = row(raw, workspace, version);
            const digest = r.digest;
            if (r.kind !== kind || !digest) throw failure("storage");
            id = r.id;
            wasm(() => group.push_verified(workspace, kind, r.id, r.data, digest));
            if (!initial && visitor === consume) {
              count++;
              bytes += r.data.length;
            }
          }
        } catch (e) {
          if (!initial) group.free();
          throw e;
        }
        if (!initial) wasm(() => visitor(group));
        if (!one && req.result.length === limit) return visit(id);
        kinds.shift();
        visit();
      });
    };
    visit();
  };
  const consume = (batch: Batch) => emit(inspect?.inspect(batch) ?? new Uint8Array());
  const start = () => {
    if (!meta || !first) throw failure("storage");
    const base = meta,
      head = first;
    meta = undefined;
    first = undefined;
    const cursor = wasm(() => new Inspection(base, head, !("export" in mode)));
    inspect = cursor;
    const actual = header({
      ...JSON.parse(cursor.metadata()),
      count: h.count,
      bytes: h.bytes,
      generation: h.generation,
      format: version,
    });
    if (
      actual.workspace !== workspace ||
      actual.incarnation !== ("fresh" in h ? h.fresh.incarnation : h.incarnation) ||
      (!("fresh" in h) &&
        (actual.name !== h.name ||
          actual.sample !== h.sample ||
          actual.prefix !== h.prefix ||
          actual.head !== h.head))
    )
      throw failure("storage");
    read(
      ["issue", "comment"],
      (batch) => cursor.references(batch),
      () => {
        emit(wasm(() => cursor.begin()));
        read(
          ["local", "person", "issue", "comment", "retired", "history", "receipt", "event"],
          consume,
          () => {
            if (count !== h.count || bytes !== h.bytes) throw failure("storage");
            if ("export" in mode) {
              if (mode.bounded && bytes - superseded > transferLimit) throw failure("limit");
              if (!("seal" in h) || !h.seal) throw failure("storage");
              const seal = Uint8Array.from(h.seal.match(/../g) ?? [], (s) =>
                Number.parseInt(s, 16),
              );
              inspect = undefined;
              emit(wasm(() => cursor.finish(h.generation, seal)));
              if (!transfer) driver.queue(new Blob(chunks, { type: "application/x-ndjson" }));
              else {
                const count = driver.tx.objectStore(records).count(range(workspace));
                count.onsuccess = driver.guard(() => {
                  if (count.result !== h.count) throw failure("storage");
                  driver.queue(buffers.splice(0));
                });
              }
              return;
            }
            inspect = undefined;
            const index = wasm(() => cursor.rebuild());
            try {
              const pages = wasm(() => index.changes());
              try {
                const table = wasm(() => index.addresses());
                const seal = hex(wasm(() => index.root(workspace, h.generation, actual.head)));
                if (!("fresh" in h) && h.seal !== seal) throw failure("storage");
                const manifest = d.tx.objectStore(indexStore),
                  content = d.tx.objectStore(images);
                manifest.delete(range(workspace));
                content.delete(range(workspace));
                for (let r = pages.pop(); r; r = pages.pop()) {
                  const key = r.key(),
                    digest = address(table, Number(key));
                  content.add(r.take(), [workspace, key, hex(digest)]);
                  manifest.add(digest, [workspace, key]);
                }
                const next = header({
                  ...actual,
                  ...(h.packed || compact ? { packed: true } : {}),
                  ...(compact ? { count: count + keyDelta, bytes: bytes - superseded } : {}),
                  seal,
                  addressed: true,
                });
                if (compact) {
                  const physical = d.tx.objectStore(records).count(range(workspace));
                  physical.onsuccess = d.guard(() => {
                    if (physical.result !== next.count) throw failure("storage");
                  });
                }
                const catalog = d.tx.objectStore(registry);
                if ("stage" in mode) {
                  catalog.add(next);
                  d.tx.objectStore(incoming).delete(0);
                } else catalog.put(next);
                d.queue(info(actual));
              } finally {
                pages.free();
              }
            } finally {
              index.free();
            }
          },
        );
      },
    );
  };
  read(
    ["local", "person", "retired"],
    consume,
    () => read(["history"], consume, start, first, true),
    meta,
  );
}
