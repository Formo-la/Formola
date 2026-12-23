// Research only. One synthetic workspace in a disposable origin. No delegated API.
// The worker transports authenticated Rust rows and commits before answering.

import init, {
  Batch,
  checked_page,
  Directory,
  history_length,
  Inspection,
  Restore,
  requires_write,
  verified,
} from "./formola_web.js";
import sqlite from "./index.mjs";

const uuid = () => crypto.randomUUID();
const now = () => BigInt(Math.floor(Date.now() / 1000));
const assert = (ok) => {
  if (!ok) throw Error("storage");
};
const hex = (b) => b.toHex();
let db, directory, generation, pool;
const run = (sql, ...bind) => db.exec(bind.length ? { sql, bind } : sql);
const rows = (sql, ...bind) => db.selectArrays(sql, bind.length ? bind : undefined);
const first = (sql, ...bind) => db.selectArray(sql, bind.length ? bind : undefined);
const one = (sql, ...bind) => db.selectValue(sql, bind.length ? bind : undefined);
const catalog = () => JSON.parse(one("SELECT json FROM catalog") ?? "null");
const record = "SELECT kind,id,payload,checksum FROM records";
const write = "INSERT INTO records VALUES(?,?,?,?)";
const point = (kind, id) => first(record + " WHERE kind=? AND id=?", kind, id);
function push(batch, ws, [kind, id, data, hash]) {
  batch.push_verified(ws, kind, id, data, hash);
}
function batchOf(ws, input) {
  const batch = new Batch();
  try {
    for (const item of input) push(batch, ws, item);
    return batch;
  } catch (e) {
    batch.free();
    throw e;
  }
}
function forget() {
  directory?.free();
  directory = generation = undefined;
}
function save(index, info, prior) {
  const pending = index.changes();
  try {
    const addresses = index.addresses();
    for (let r = pending.pop(); r; r = pending.pop()) {
      const slot = Number(r.key()),
        start = slot * 32;
      if (prior)
        assert(
          checked_page(
            one("SELECT data FROM pages WHERE slot=?", slot),
            prior.subarray(start, start + 32),
          ),
        );
      run(
        "INSERT OR REPLACE INTO pages VALUES(?,?,?)",
        slot,
        addresses.subarray(start, start + 32),
        r.take(),
      );
    }
    info.seal = hex(index.root(info.workspace, info.generation, info.head));
    generation = info.generation;
    run("INSERT OR REPLACE INTO catalog VALUES(1,?)", JSON.stringify(info));
  } finally {
    pending.free();
  }
}
function checkSize(expected) {
  const [n, bytes] = first("SELECT records,bytes FROM metadata");
  assert(n === one("SELECT count(*) FROM records"));
  if (expected && (n !== expected.count || bytes !== expected.bytes))
    throw Error("catalog mismatch");
  return [n, bytes];
}
function manifest(h, writing) {
  if (generation !== h.generation) {
    forget();
    directory = new Directory();
    const pages = rows("SELECT slot,data FROM pages ORDER BY slot");
    assert(pages.length === 64);
    for (const [i, [slot, data]] of pages.entries()) {
      assert(slot === i);
      directory.load(data);
    }
    generation = h.generation;
    writing = true;
  }
  assert(hex(directory.root(h.workspace, h.generation, h.head)) === h.seal);
  if (writing) {
    const digests = directory.addresses();
    const pages = rows("SELECT slot,hash FROM pages ORDER BY slot");
    assert(pages.length === 64);
    for (const [i, [slot, hash]] of pages.entries())
      assert(slot === i && hash.length === 32 && hash.every((b, j) => b === digests[32 * i + j]));
    return digests;
  }
}
// Reuse the two Rust passes, including referential closure, history continuity,
// workspace rebinding and trailer. Only physical traversal differs from IDB.
async function audit(h, file) {
  const ws = h.workspace;
  const [count, bytes] = checkSize(file ? h : undefined);
  const inspector = new Inspection(
    batchOf(ws, rows(record + " WHERE kind IN ('local','person','retired') ORDER BY kind,id")),
    batchOf(ws, rows(record + " WHERE kind='history' ORDER BY id LIMIT 1")),
    !file,
  );
  const actual = JSON.parse(inspector.metadata());
  assert(
    actual.workspace === ws &&
      actual.incarnation === h.incarnation &&
      (!file || actual.head === h.head),
  );
  let seen = 0,
    size = 0;
  async function visit(kinds, refs) {
    for (const kind of kinds) {
      let last = null;
      const limit = kind === "history" ? 4 : 128;
      for (;;) {
        const part =
          last === null
            ? rows(record + " WHERE kind=? ORDER BY id LIMIT ?", kind, limit)
            : rows(record + " WHERE kind=? AND id>? ORDER BY id LIMIT ?", kind, last, limit);
        if (!part.length) break;
        const batch = batchOf(ws, part);
        if (refs) inspector.references(batch);
        else {
          seen += part.length;
          for (const row of part) size += row[2].length;
          const output = inspector.inspect(batch);
          if (file && output.length) await file.write(output);
        }
        if (part.length < limit) break;
        last = part.at(-1)[1];
      }
    }
  }
  await visit(["issue", "comment"], true);
  const start = inspector.begin();
  if (file) await file.write(start);
  await visit(
    ["local", "person", "issue", "comment", "retired", "history", "receipt", "event"],
    false,
  );
  assert(count === seen && bytes === size);
  if (file) await file.write(inspector.finish(h.generation, Uint8Array.fromHex(h.seal)));
  else {
    const index = inspector.rebuild();
    try {
      save(index, { ...actual, count, bytes, generation: uuid() });
    } finally {
      index.free();
      forget();
    }
  }
}
async function restore(input) {
  assert(!catalog());
  const ws = uuid(),
    person = uuid(),
    device = uuid(),
    incarnation = uuid();
  const decoder = new Restore(
    ws,
    person,
    device,
    incarnation,
    uuid().replaceAll("-", "").slice(0, 12).toUpperCase(),
    now(),
  );
  run(
    "INSERT INTO metadata(id,workspace,incarnation,person,device,anchor,reader,writer,head,generation,objects) VALUES(1,?,?,?,?,x'',1,1,0,0,x'')",
    ws,
    incarnation,
    person,
    device,
  );
  const put = db.prepare(write);
  try {
    for (let offset = 0; offset < input.size; offset += 1048576) {
      const batch = decoder.feed(
        new Uint8Array(await input.slice(offset, offset + 1048576).arrayBuffer()),
      );
      try {
        for (let r = batch.pop(); r; r = batch.pop()) {
          const kind = r.kind(),
            id = r.key(),
            hash = r.digest(ws);
          put.bind([kind, id, r.take(), hash]).step();
          put.reset(true);
        }
      } finally {
        batch.free();
      }
    }
  } finally {
    put.finalize();
  }
  decoder.finish();
  await audit({ workspace: ws, incarnation });
  return checkSize();
}
function execute(bytes, writing) {
  const h = catalog(),
    ws = h.workspace;
  const prior = manifest(h, writing);
  checkSize(h);
  const tail = first(record + " WHERE kind='history' ORDER BY id DESC LIMIT 1");
  const n = tail ? history_length(ws, tail[1], tail[2], tail[3]) : 0;
  let batch = batchOf(
    ws,
    rows(record + " WHERE kind BETWEEN 'local' AND 'person' ORDER BY kind,id"),
  );
  let engine;
  try {
    const keys = directory.prepare(batch, bytes);
    if (
      keys === undefined ||
      directory.needs_assignments() ||
      directory.history_start() !== undefined
    )
      throw Error("unsupported probe path");
    const read = db.prepare(record + " WHERE kind=? AND id=?");
    try {
      for (const [kind, id] of JSON.parse(keys)) {
        if (read.bind([kind, id]).step()) push(batch, ws, read.get([]));
        else assert(!directory.required(kind, id));
        read.reset(true);
      }
    } finally {
      read.finalize();
    }
    const owned = batch;
    batch = undefined;
    engine = directory.open(owned, n);
    assert(
      engine.current(ws, h.incarnation, h.head) &&
        engine.name() === h.name &&
        engine.prefix() === h.prefix &&
        engine.is_sample() === h.sample,
    );
    directory.verify_engine(engine);
    const result = engine.execute(bytes, writing ? uuid() : "", now());
    if (engine.head() !== h.head) {
      assert(writing);
      batch = engine.write_batch(false);
      directory.update(engine, batch);

      for (let r = engine.next_record(batch); r; r = engine.next_record(batch)) {
        const kind = r.kind(),
          id = r.key(),
          hash = r.digest(ws),
          data = r.take();
        const old = point(kind, id);
        if (old) assert(verified(ws, kind, id, old[2], old[3]));
        if (!data.length) run("DELETE FROM records WHERE kind=? AND id=?", kind, id);
        else
          run(
            write +
              " ON CONFLICT(kind,id) DO UPDATE SET payload=excluded.payload,checksum=excluded.checksum",
            kind,
            id,
            data,
            hash,
          );
      }
      const [count, size] = first("SELECT records,bytes FROM metadata");
      save(directory, { ...h, count, bytes: size, generation: uuid(), head: engine.head() }, prior);
    }
    return JSON.parse(result);
  } finally {
    engine?.free();
    batch?.free();
  }
}
async function dispatch({ method, input, inject }) {
  if (method === "migrations") return migrationTrial(input);
  if (method === "list") return catalog();
  if (method === "stats")
    return {
      pages: one("PRAGMA page_count"),
      size: one("PRAGMA page_size"),
      records: checkSize(catalog())[0],
      integrity: one("PRAGMA integrity_check"),
    };
  const writing =
    method === "restore" ||
    (method === "request" && requires_write(JSON.parse(new TextDecoder().decode(input)).method));
  let file;
  try {
    if (inject === "full") run("PRAGMA max_page_count=" + one("PRAGMA page_count"));
    run(writing ? "BEGIN IMMEDIATE" : "BEGIN");
    if (inject === "missing") {
      run(
        "DELETE FROM records WHERE kind='history' AND id=(SELECT min(id) FROM records WHERE kind='history')",
      );
      if (one("SELECT changes()") !== 1) throw Error("failed injection");
    }
    let result;
    if (method === "restore") result = await restore(input);
    else if (method === "export") {
      file = await input.createWritable({ mode: "exclusive" });
      await audit(catalog(), file);
    } else result = execute(input, writing);
    if (inject === "full") run("CREATE TABLE quota_probe AS SELECT zeroblob(1048576) AS full");
    if (inject === "rollback") throw Error("rollback");
    if (inject === "crash") {
      postMessage({ interrupted: true });
      return;
    }
    run("COMMIT");
    if (file) await file.close();
    return result;
  } catch (e) {
    forget();
    try {
      run("ROLLBACK");
    } catch {}
    if (file) await file.abort();
    throw e;
  } finally {
    if (inject === "full") run("PRAGMA max_page_count=2147483646");
  }
}
async function start(schema) {
  const [s] = await Promise.all([
    sqlite(),
    init({ module_or_path: new URL("./formola_web_bg.wasm", import.meta.url) }),
  ]);
  pool = await s.installOpfsSAHPoolVfs({ initialCapacity: 4, preserveOnInitFailure: true });
  db = new pool.OpfsSAHPoolDb("/probe.sqlite3", "c");
  run("PRAGMA synchronous=FULL; PRAGMA journal_mode=DELETE; PRAGMA temp_store=MEMORY");
  assert(one("PRAGMA synchronous") === 2 && one("PRAGMA journal_mode") === "delete");
  if (!one("PRAGMA user_version")) db.transaction(() => run(schema));
  assert(one("PRAGMA user_version") === 1);
  return { version: s.version.libVersion, vfs: pool.vfsName };
}
// After the timed S workload only. A separate OPFS file in the same VFS.
async function migrationTrial(steps) {
  const trial = new pool.OpfsSAHPoolDb("/native.sqlite3", "c");
  try {
    const versions = [];
    for (const sql of steps) {
      trial.transaction(() => trial.exec(sql));
      versions.push(trial.selectValue("PRAGMA user_version"));
    }
    const plan = trial.selectArrays(
      "EXPLAIN QUERY PLAN SELECT payload,checksum FROM records WHERE kind=? AND id=?",
      ["issue", "id"],
    );
    const group = first(record + " WHERE kind='history' ORDER BY id LIMIT 1");
    const valid = trial.selectValue("SELECT json_valid(CAST(? AS TEXT))", [group[2]]);
    let rejected = false;
    try {
      trial.exec({ sql: write, bind: group });
    } catch (e) {
      if (!/malformed JSON/i.test(e.message)) throw e;
      rejected = true;
    }
    const shape =
      trial
        .selectValues("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY type,name")
        .join("\0") + "\0";
    return {
      shape: hex(
        new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(shape))),
      ),
      versions,
      plan,
      valid,
      rejected,
      integrity: trial.selectValue("PRAGMA integrity_check"),
    };
  } finally {
    trial.close();
  }
}
self.onmessage = async ({ data }) => {
  try {
    if (data.method === "open") {
      await navigator.locks.request("formola-opfs-trial", { ifAvailable: true }, async (lock) => {
        if (!lock) return postMessage({ error: "busy" });
        postMessage({ ok: await start(data.input) });
        await new Promise(() => {});
      });
    } else postMessage({ ok: await dispatch(data) });
  } catch (e) {
    postMessage({ error: typeof e === "string" ? e : String(e.message), code: e.resultCode });
  }
};
