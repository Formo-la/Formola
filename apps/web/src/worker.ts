// The package step binds these names to a deterministic, allowlisted set of
// public, same-origin assets. Never persist user requests or IndexedDB records.
import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Logger from "effect/Logger";

declare const cacheName: string;
declare const assets: readonly { url: string; integrity: string }[];
const prefix = "formola:assets:";
const absolute = (url: string) => new URL(url, import.meta.url).href;
const known = new Set(assets.map(({ url }) => absolute(url)));
const host = <A>(call: (signal: AbortSignal) => Promise<A>) =>
  Effect.tryPromise({ try: call, catch: () => "offline" as const });

const install = Effect.gen(function* () {
  const target = yield* host(() => caches.open(prefix + cacheName));
  yield* Effect.forEach(
    assets,
    (entry) =>
      Effect.gen(function* () {
        const url = absolute(entry.url);
        const response = yield* host((signal) =>
          fetch(url, {
            integrity: entry.integrity,
            credentials: "omit",
            redirect: "error",
            referrerPolicy: "no-referrer",
            cache: "no-store",
            mode: "same-origin",
            signal,
          }),
        );
        if (response.status !== 200) return yield* Effect.fail("incomplete" as const);
        yield* host(() => target.put(url, response));
      }),
    { concurrency: 2, discard: true },
  );
  const keys = yield* host(() => target.keys());
  if (keys.length !== assets.length || keys.some((request) => !known.has(request.url)))
    return yield* Effect.fail("incomplete" as const);
}).pipe(
  // Failed generations must not consume the remaining origin quota. The
  // name commits to this worker and its full manifest, never the prior set.
  Effect.onExit((exit) =>
    Exit.isSuccess(exit)
      ? Effect.void
      : host(() => caches.delete(prefix + cacheName)).pipe(Effect.timeout(2000), Effect.ignore),
  ),
);

// Use normal browser activation. A prior controlling worker and its full
// cache stay available while existing clients depend on that generation.
const activate = Effect.gen(function* () {
  const keys = yield* host(() => caches.keys());
  const obsolete = keys.filter((name) => name.startsWith(prefix) && name !== prefix + cacheName);
  yield* Effect.forEach(obsolete, (name) => host(() => caches.delete(name)), {
    concurrency: 1,
    discard: true,
  });
});

// One lookup per offline asset. A missing generation must stay missing,
// even if another cache contains a response for the same public URL.
const load = (url: string) => host(() => caches.match(url, { cacheName: prefix + cacheName }));

async function run<A>(operation: Effect.Effect<A, string>) {
  const result = await Effect.runPromiseExit(
    operation.pipe(Effect.timeout(30_000), Effect.provide(Logger.layer([]))),
  );
  if (Exit.isFailure(result)) throw new Error("Public assets unavailable");
  return result.value;
}

function lifecycle(effect: Effect.Effect<void, string>) {
  return (event: Event) => {
    if ("waitUntil" in event && typeof event.waitUntil === "function") event.waitUntil(run(effect));
  };
}
addEventListener("install", lifecycle(install));
addEventListener("activate", lifecycle(activate));
addEventListener("fetch", (event: Event) => {
  if (
    !("request" in event) ||
    !(event.request instanceof Request) ||
    !("respondWith" in event) ||
    typeof event.respondWith !== "function"
  )
    return;
  const request = event.request;
  if (request.method !== "GET" || !known.has(request.url)) return;
  event.respondWith(
    run(load(request.url)).then((response) => response ?? new Response(null, { status: 503 })),
  );
});
