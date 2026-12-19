// Test bridge. One outstanding request per disposable page.
export async function open(kind) {
  const expect = (value) => {
    if (!value.ok) throw Error(value.error.code);
    return value.value;
  };
  if (kind === "idb") {
    const client = expect(await (await import("./client.js")).openClient());
    return {
      catalog: async () => expect(await client.list()).items[0],
      restore: async (file) => expect(await client.importArchive(file)),
      export: async (ws, target) => expect(await client.writeArchive(ws, target)),
      request: async (ws, bytes, inject) => {
        const proto = IDBObjectStore.prototype,
          original = proto.put;
        if (inject)
          proto.put = function (...args) {
            const result = original.apply(this, args);
            if (this.name === "workspaces") {
              if (inject === "full") throw new DOMException("synthetic", "QuotaExceededError");
              if (inject === "rollback") this.transaction.abort();
            }
            return result;
          };
        try {
          const result = await client.request(ws, bytes);
          return result.ok
            ? { ok: result.value }
            : { error: result.error.code, detail: result.error.recovery };
        } finally {
          if (inject) proto.put = original;
        }
      },
      close: () => client.close(),
    };
  }
  const worker = new Worker("./sqlite.mjs", { type: "module" });
  const rpc = (method, input, inject) =>
    new Promise((resolve, reject) => {
      worker.onmessage = (e) => resolve(e.data);
      worker.onerror = (e) => reject(Error(e.message));
      worker.postMessage({ method, input, inject });
    });
  const call = async (method, input) => {
    const res = await rpc(method, input);
    if (res.error) throw Error(res.error);
    return res.ok;
  };
  const info = await call("open", await (await fetch("./schema.sql")).text());
  return {
    info,
    catalog: () => call("list"),
    restore: (input) => call("restore", input),
    stats: () => call("stats"),
    migrations: (steps) => call("migrations", steps),
    export: (_, file) => call("export", file),
    request: (_, bytes, inject) => rpc("request", bytes, inject),
    close: () => worker.terminate(),
  };
}

export async function exercise(client, size, turns, expected) {
  const check = (ok, key) => {
    if (!ok) throw Error(key);
  };
  const ws = await client.catalog();
  const result = { samples: [] };
  const request = async (method, params, key) => {
    const start = performance.now();
    const id = crypto.randomUUID().replaceAll("-", "");
    const bytes = new TextEncoder().encode(
      JSON.stringify({ v: 2, id, method, params, timeoutMs: 30000 }),
    );
    const res = await client.request(ws.workspace, bytes);
    if (!res.ok || res.ok.id !== id) throw Error(method + " " + res.error);
    const ms = performance.now() - start;
    if (key) result[key] = ms;
    return [res.ok.result, ms];
  };
  const query = async (method, params, key) => (await request(method, params, key))[0];
  const first = await query("issue.list", { limit: 50 }, "first");
  check(first.items.length === 50 && first.counts.open === (size * 4) / 5, "initial page");
  result.navigationToFirst = performance.now();
  const [row] = first.items,
    issue = row.issue;
  const get = await query("issue.get", { issue }, "firstGet");
  check(get.priority === expected && get.revision === row.revision, "reopen");
  const warm = await query("issue.get", { issue }, "warmGet");
  check(warm.revision === get.revision && warm.priority === expected, "warm");
  const next = await query("issue.list", { limit: 50, cursor: first.next }, "next");
  check(
    next.items.length === Math.min((size * 4) / 5 - 50, 50) &&
      new Set(first.items.concat(next.items).map((i) => i.issue)).size === 50 + next.items.length,
    "pagination",
  );
  const done = await query("issue.list", { limit: 50, status: "done" }, "filtered");
  check(
    done.items.length === Math.min(50, size / 5) && done.items.every((x) => x.status === "done"),
    "filter",
  );
  const history = await query("issue.history", { issue }, "history");
  check(history.items.length >= 3, "history");
  const text = { text: "rare41", showDone: true };
  const began = performance.now();
  let search,
    seen = new Set();
  do {
    search = await query("issue.list", search ? { ...text, cursor: search.next } : text);
    for (const item of search.items) {
      check(!seen.has(item.issue), "repeated hit");
      seen.add(item.issue);
    }
    check(seen.size <= size / 100, "search total");
  } while (search.next && seen.size < Math.min(50, size / 100));
  result.search = performance.now() - began;
  check(seen.size >= Math.min(size / 100, 50), "search");
  const countStart = performance.now();
  let counts,
    pages = 0;
  do {
    counts = await query("issue.count", counts ? { ...text, cursor: counts.next } : text);
    check(++pages <= 1024, "traversal");
  } while (counts.next);
  check(counts.counts.total === size / 100, "count");
  result.count = performance.now() - countStart;
  result.windows = pages;
  result.hits = counts.counts.total;
  let rev = row.revision;
  let priority = expected;
  for (let n = 0; n <= turns; n++) {
    priority = priority === "urgent" ? "high" : "urgent";
    const op = crypto.randomUUID();
    const [receipt, edit] = await request("issue.update", {
      op,
      issue,
      incarnation: ws.incarnation,
      expected: rev,
      patch: { priority },
    });
    check(
      receipt.op === op && receipt.durability === "local" && receipt.revision !== rev,
      "commit",
    );
    rev = receipt.revision;
    const [read, get] = await request("issue.get", { issue });
    check(read.revision === rev && read.priority === priority, "readback");
    const [listed, list] = await request("issue.list", { limit: 50 });
    check(
      listed.items.some(
        (i) => i.issue === issue && i.revision === rev && i.priority === priority,
      ) && listed.counts.open === (size * 4) / 5,
      "list",
    );
    if (n) result.samples.push([edit, get, list]);
    else result.firstEdit = edit;
  }
  const last = await query("issue.history", { issue }, "historyAfter");
  check(last.items.length >= 4, "append");
  Object.assign(result, { priority, issue, rev, ws });
  return result;
}
