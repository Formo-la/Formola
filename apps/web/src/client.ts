import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Layer from "effect/Layer";
import * as Schema from "effect/Schema";
import init, { can_browse, Engine, fault, requires_write } from "../gen/formola_web.js";
import { faultCodes, integrity } from "../gen/version";
import { archive, boundedExport, restore, writeArchive } from "./archive";
import {
  classify,
  deadline,
  decode,
  failure,
  type HostError,
  noLogs,
  Platform,
  platform,
  type Reply,
  type Result,
  reply,
  setup,
  strict,
  transferLimit,
  uuid,
} from "./boundary";
import { execute, list, Projection, type Workspace, waitForChange } from "./database";
import { commit, type DraftRecovery, type DraftTrigger, type DraftView, draft } from "./drafts";
import { type AppearanceChange, appearance, type StoredAppearance } from "./preferences";

export { schemaDigest, viewsDigest } from "../gen/version";
export type { Fault, Reply, Request, Result } from "./boundary";
export type { Workspace } from "./database";
export type { DraftRecovery, DraftTrigger, DraftView } from "./drafts";
export type { Appearance, AppearanceChange, StoredAppearance } from "./preferences";

const services = Layer.merge(platform, noLogs);
type Task<A> = Effect.Effect<A, HostError, Platform>;
type Preview = { mode: "read_only"; result: Reply; output: Uint8Array };
type Storage = { persistent: boolean; usage?: number; quota?: number };
type NewWorkspace = { name: string } | { sample: true } | { input: Uint8Array };
type Slot = {
  workspace: string;
  incarnation: string;
  person: string;
  device: string;
  suffix: string;
};

export interface Client {
  list(
    after?: string,
    signal?: AbortSignal,
  ): Promise<Result<{ items: Workspace[]; next: string | null }>>;
  create(input: { name: string }, signal?: AbortSignal): Promise<Result<Workspace>>;
  sample(signal?: AbortSignal): Promise<Result<Workspace>>;
  importWorkspace(input: Uint8Array, signal?: AbortSignal): Promise<Result<Workspace>>;
  preview(input: Uint8Array, request: Uint8Array, signal?: AbortSignal): Promise<Result<Preview>>;
  request(workspace: string, input: Uint8Array, signal?: AbortSignal): Promise<Result<Reply>>;
  exportWorkspace(workspace: string, signal?: AbortSignal): Promise<Result<Uint8Array>>;
  storage(signal?: AbortSignal): Promise<Result<Storage>>;
  requestPersistence(signal?: AbortSignal): Promise<Result<boolean>>;
  nextChange(signal: AbortSignal): Promise<Result<void>>;
  close(): void;
}

const copyInput = Schema.Struct({
  issue: uuid,
  expected: uuid,
  viewSequence: Schema.String.check(Schema.isPattern(/^(0|[1-9][0-9]{0,19})$/)),
  historyLimit: Schema.optionalKey(
    Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 100 })),
  ),
});
const copyResult = Schema.Struct({
  text: Schema.String,
  provisional: Schema.Boolean,
  historyTruncated: Schema.Boolean,
});
const undoRequest = Schema.Struct({
  incarnation: uuid,
  items: Schema.Array(Schema.Struct({ issue: uuid, original: uuid, op: uuid })),
});
const undoResult = Schema.Struct({
  items: Schema.Array(
    Schema.Struct({
      issue: uuid,
      original: uuid,
      op: uuid,
      command: Schema.optionalKey(
        Schema.Struct({
          method: Schema.Literals(["issue.update", "issue.delete", "issue.restore"]),
          params: Schema.JsonObject,
        }),
      ),
      error: Schema.optionalKey(Schema.String),
    }),
  ),
});
export interface DeviceClient extends Client {
  importArchive(input: Blob, signal?: AbortSignal): Promise<Result<Workspace>>;
  exportArchive(workspace: string, signal?: AbortSignal): Promise<Result<Blob>>;
  writeArchive(
    workspace: string,
    target: FileSystemFileHandle,
    signal?: AbortSignal,
  ): Promise<Result<number>>;
  rebuildDirectory(workspace: string, signal?: AbortSignal): Promise<Result<Workspace>>;
  compactIssues(workspace: string, signal?: AbortSignal): Promise<Result<Workspace>>;
  removeSample(
    workspace: string,
    incarnation: string,
    head: string,
    signal?: AbortSignal,
  ): Promise<Result<void>>;
  copyPreview(
    workspace: string,
    input: typeof copyInput.Type,
    signal?: AbortSignal,
  ): Promise<Result<typeof copyResult.Type>>;
  prepareUndo(
    workspace: string,
    input: Uint8Array,
    signal?: AbortSignal,
  ): Promise<Result<typeof undoResult.Type>>;
  appearance(change?: AppearanceChange, signal?: AbortSignal): Promise<Result<StoredAppearance>>;
}
const clock = () => BigInt(Math.floor(Date.now() / 1000));

function allocate(crypto: Crypto): Slot {
  return {
    workspace: crypto.randomUUID(),
    incarnation: crypto.randomUUID(),
    person: crypto.randomUUID(),
    device: crypto.randomUUID(),
    suffix: crypto.randomUUID().replaceAll("-", "").slice(0, 12).toUpperCase(),
  };
}
function createEngine(slot: Slot, spec: NewWorkspace) {
  const { workspace, incarnation, person, device, suffix } = slot;
  if ("input" in spec)
    return Engine.import_stream(
      spec.input,
      workspace,
      person,
      device,
      incarnation,
      suffix,
      clock(),
    );
  if ("sample" in spec) return Engine.sample(workspace, person, device, incarnation);
  return Engine.create(workspace, spec.name, person, device, incarnation);
}

const foreign = <A>(run: () => A) =>
  Effect.try({
    try: run,
    catch: (reason) => {
      if (typeof reason === "string" && faultCodes.has(reason)) return failure(reason);
      throw reason;
    },
  });

// The adapter consumes the input synchronously in bounded chunks. Reject shared backing.
function transfer(source: Uint8Array): Effect.Effect<Uint8Array, HostError> {
  if (!(source instanceof Uint8Array) || !(source.buffer instanceof ArrayBuffer) || !source.length)
    return Effect.fail(failure("invalid"));
  if (source.length > transferLimit) return Effect.fail(failure("limit"));
  return Effect.succeed(source);
}

function response(raw: string, id: string) {
  return Effect.gen(function* () {
    const value: unknown = yield* Effect.sync(() => JSON.parse(raw));
    const decoded = yield* Schema.decodeUnknownEffect(reply)(value, {
      onExcessProperty: "ignore",
    }).pipe(Effect.mapError(() => failure("internal", true)));
    if (decoded.id !== id) return yield* failure("internal", true);
    return decoded;
  });
}

const preview = (source: Uint8Array, request: Uint8Array) =>
  Effect.scoped(
    Effect.gen(function* () {
      const input = yield* transfer(source);
      const { bytes, envelope } = yield* decode(request);
      const { crypto } = yield* Platform;
      const slot = allocate(crypto);
      const engine = yield* Effect.acquireRelease(
        foreign(() => createEngine(slot, { input })),
        (handle) => Effect.sync(() => handle.free()),
      );
      const raw = yield* foreign(() => engine.inspect(bytes, clock()));
      const result = yield* response(raw, envelope.id);
      const output = yield* foreign(() => engine.export_jsonl());
      return { mode: "read_only" as const, result, output };
    }),
  );

const storage = Effect.gen(function* () {
  const { storage } = yield* Platform;
  if (!storage) return yield* failure("unavailable");
  const persistent = yield* Effect.tryPromise({
    try: () => storage.persisted(),
    catch: () => failure("unavailable"),
  });
  const estimate = yield* Effect.tryPromise({
    try: () => storage.estimate(),
    catch: () => failure("unavailable"),
  });
  return {
    persistent,
    ...(estimate.usage === undefined ? {} : { usage: estimate.usage }),
    ...(estimate.quota === undefined ? {} : { quota: estimate.quota }),
  };
});
const requestPersistence = Effect.gen(function* () {
  const { storage } = yield* Platform;
  if (!storage) return yield* failure("unavailable");
  return yield* Effect.tryPromise({
    try: () => storage.persist(),
    catch: () => failure("unavailable"),
  });
});

// No retained Effect services. Each host request owns its own layer scope and
// signal. The only durable authority is the IndexedDB transaction.
async function run<A>(
  task: Task<A>,
  signal: AbortSignal | undefined,
  oneShot = true,
): Promise<Result<A>> {
  const scoped = Effect.provide(task, services);
  const work = oneShot ? deadline(scoped, 30_000) : scoped;
  const exit = await Effect.runPromiseExit(work, signal ? { signal } : {});
  // JS can abort in the same delivery turn in which a callback wins an
  // Effect race. Never acknowledge a write back to a disposed consumer.
  if (signal?.aborted && Exit.isSuccess(exit))
    return classify(Exit.fail(failure("cancelled", true)));
  return classify(exit);
}

type DraftCall = (
  workspace: string,
  input: Uint8Array,
  signal?: AbortSignal,
) => Promise<Result<DraftView>>;
const sessions = new WeakMap<Client, DraftCall>();

/** Host-local recovery only. The caller must dispatch any pending issue.update explicitly. */
export function editDraft(
  client: Client,
  workspace: string,
  input: Uint8Array,
  signal?: AbortSignal,
) {
  const call = sessions.get(client);
  return call
    ? call(workspace, input, signal)
    : run<DraftView>(Effect.fail(failure("denied")), signal);
}

/** A new trigger arms a fresh intent. Reconcile checks the exact reviewed
 * checkpoint without dispatch. Retry sends only its stored operation. */
export async function commitDraft(
  client: Client,
  workspace: string,
  trigger: DraftTrigger | DraftRecovery,
  signal?: AbortSignal,
) {
  const task = commit(
    trigger,
    (bytes, cancel) => editDraft(client, workspace, bytes, cancel),
    (bytes, cancel) => client.request(workspace, bytes, cancel),
  );
  const result = await run(task, signal);
  if (!result.ok && result.error.outcome === "unknown")
    return { ok: false as const, error: { ...result.error, recovery: "check_draft" } };
  return result;
}

const client = (): DeviceClient => {
  const cache = new Projection();
  const lifetime = new AbortController();
  let busy = false;
  let listening = false;
  const invoke = async <A>(
    task: Task<A>,
    signal?: AbortSignal,
    oneShot = true,
  ): Promise<Result<A>> => {
    if (busy) return run(Effect.fail(failure("busy")), signal);
    const both = signal ? AbortSignal.any([signal, lifetime.signal]) : lifetime.signal;
    busy = true;
    try {
      const result = await run(task, both, oneShot);
      if (!result.ok && result.error.recovery !== "export_free_space") {
        // The code and unknown outcome are the only inputs to this trusted
        // binding. Reuse the Rust protocol's full recovery vocabulary.
        const detail = JSON.parse(fault(result.error.code, result.error.outcome === "unknown"));
        return { ok: false, error: detail };
      }
      return result;
    } finally {
      busy = false;
    }
  };
  const install = async (
    spec: Effect.Effect<NewWorkspace, HostError>,
    signal?: AbortSignal,
  ): Promise<Result<Workspace>> => {
    const installed = await invoke(
      Effect.scoped(
        Effect.gen(function* () {
          const until = performance.now() + 30_000;
          const source = yield* spec;
          const { crypto } = yield* Platform;
          const slot = allocate(crypto);
          // Finish checked parsing before opening a browser transaction.
          const engine = yield* Effect.acquireRelease(
            foreign(() => createEngine(slot, source)),
            (handle) => Effect.sync(() => handle.free()),
          );
          return yield* execute({
            workspace: slot.workspace,
            token: crypto.randomUUID(),
            until,
            cache,
            create: { incarnation: slot.incarnation, engine },
            decide: (_, meta) => meta,
          });
        }),
      ),
      signal,
    );
    // Setup has no operation ID. A lost reply requires catalog inspection.
    if (!installed.ok && installed.error.outcome === "unknown")
      return { ok: false, error: { ...installed.error, recovery: "check_registry" } };
    return installed;
  };
  function inspect(
    workspace: string,
    review: "copy" | "undo",
    packet: Uint8Array,
    decide: (engine: Engine) => string,
  ) {
    return Effect.gen(function* () {
      yield* strict(uuid, workspace);
      return yield* execute({
        workspace,
        token: undefined,
        cache,
        review,
        packet,
        until: performance.now() + 30_000,
        decide,
      });
    });
  }
  const maintain = (workspace: string, operation: true | "compact", signal?: AbortSignal) =>
    invoke(
      Effect.gen(function* () {
        const result = yield* archive(cache, workspace, operation);
        if (result instanceof Blob) return yield* failure("internal");
        return result;
      }),
      signal,
      false,
    );
  const handle: DeviceClient = {
    importArchive: async (input, signal) => {
      const result = await invoke(restore(cache, input, allocate), signal, false);
      if (!result.ok && result.error.outcome === "unknown")
        return { ok: false, error: { ...result.error, recovery: "check_registry" } };
      return result;
    },
    writeArchive: (workspace, target, signal) =>
      invoke(writeArchive(cache, workspace, target), signal, false),
    exportArchive: (workspace, signal) =>
      invoke(
        Effect.gen(function* () {
          const result = yield* archive(cache, workspace, false);
          if (!(result instanceof Blob)) return yield* failure("internal");
          return result;
        }),
        signal,
        false,
      ),
    rebuildDirectory: (workspace, signal) => maintain(workspace, true, signal),
    compactIssues: (workspace, signal) => maintain(workspace, "compact", signal),
    removeSample: (workspace, incarnation, head, signal) =>
      invoke(
        Effect.gen(function* () {
          yield* strict(uuid, workspace);
          yield* strict(uuid, incarnation);
          if (typeof head !== "string" || !/^(0|[1-9][0-9]{0,19})$/.test(head))
            return yield* failure("invalid");
          const { crypto } = yield* Platform;
          return yield* execute({
            workspace,
            token: crypto.randomUUID(),
            cache,
            verify: true,
            remove: { incarnation, head },
            until: performance.now() + 30_000,
            decide: () => undefined,
          });
        }),
        signal,
      ),
    copyPreview: (workspace, input, signal) =>
      invoke(
        Effect.gen(function* () {
          const q = yield* strict(copyInput, input);
          const raw = yield* inspect(
            workspace,
            "copy",
            new TextEncoder().encode(JSON.stringify(q)),
            (engine) => engine.copy_preview(q.issue, q.expected, q.viewSequence, q.historyLimit),
          );
          return yield* strict(copyResult, JSON.parse(raw));
        }),
        signal,
      ),
    prepareUndo: (workspace, input, signal) =>
      invoke(
        Effect.gen(function* () {
          if (!(input instanceof Uint8Array) || input.length >= 256 * 1024)
            return yield* failure("invalid");
          const bytes = new Uint8Array(input);
          const raw = yield* inspect(workspace, "undo", bytes, (engine) =>
            engine.prepare_undo(bytes),
          );
          // Rust first enforces the closed grammar, byte bounds and unique keys.
          // Correlate each proposed command with the reviewed operation.
          const request = yield* strict(
            undoRequest,
            JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes)),
          );
          const result = yield* strict(undoResult, JSON.parse(raw));
          if (result.items.length !== request.items.length) return yield* failure("internal");
          for (const [index, item] of result.items.entries()) {
            const target = request.items[index];
            if (
              !target ||
              item.issue !== target.issue ||
              item.original !== target.original ||
              item.op !== target.op ||
              (item.command === undefined) === (item.error === undefined)
            )
              return yield* failure("internal");
            if (item.command) {
              const p = item.command.params;
              if (
                p.issue !== target.issue ||
                p.op !== target.op ||
                p.incarnation !== request.incarnation ||
                !Schema.is(uuid)(p.expected)
              )
                return yield* failure("internal");
            }
          }
          return result;
        }),
        signal,
      ),
    appearance: (change, signal) => invoke(appearance(cache, change), signal),
    list: (after, signal) =>
      invoke(
        Effect.gen(function* () {
          if (after !== undefined) yield* strict(uuid, after);
          return yield* list(cache, performance.now() + 5000, after);
        }),
        signal,
      ),
    create: (value, signal) => install(strict(setup, value), signal),
    sample: (signal) => install(Effect.succeed({ sample: true }), signal),
    importWorkspace: (source, signal) =>
      install(
        Effect.suspend(() => transfer(source)).pipe(Effect.map((input) => ({ input }))),
        signal,
      ),
    preview: (source, input, signal) => invoke(preview(source, input), signal),
    request: (workspace, source, signal) =>
      invoke(
        Effect.gen(function* () {
          const start = performance.now();
          yield* strict(uuid, workspace);
          const { bytes, envelope } = yield* decode(source);
          const ms = envelope.timeoutMs ?? 5000;
          const { crypto } = yield* Platform;
          const mutation = requires_write(envelope.method);
          const raw = yield* deadline(
            execute({
              workspace,
              token: mutation ? crypto.randomUUID() : undefined,
              browse: can_browse(envelope.method),
              issuePage: envelope.method === "issue.list" || envelope.method === "issue.count",
              packet: bytes,
              until: start + ms,
              cache,
              decide: (engine) =>
                engine.execute(bytes, mutation ? crypto.randomUUID() : "", clock()),
            }),
            ms,
          );
          return yield* response(raw, envelope.id);
        }),
        signal,
      ),
    exportWorkspace: (workspace, signal) => invoke(boundedExport(cache, workspace), signal),
    storage: (signal) => invoke(storage, signal),
    requestPersistence: (signal) => invoke(requestPersistence, signal),
    nextChange: async (signal) => {
      if (listening) return run(Effect.fail(failure("busy")), signal);
      listening = true;
      try {
        return await run(waitForChange, AbortSignal.any([signal, lifetime.signal]), false);
      } finally {
        listening = false;
      }
    },
    close: () => {
      lifetime.abort();
      cache.close();
    },
  };
  sessions.set(handle, async (workspace, input, signal) => {
    const result = await invoke(draft(cache, workspace, input), signal);
    if (!result.ok && result.error.outcome === "unknown")
      return { ok: false, error: { ...result.error, recovery: "check_draft" } };
    return result;
  });
  return handle;
};

// One Wasm module per JavaScript realm. A waiting client's signal owns
// its subscription only. Cancel the shared fetch when the last caller
// leaves, but never start two module instantiations over the same bindings.
type Loading = { pending: Promise<boolean>; fetch: AbortController | undefined; users: number };
let loading: Loading | undefined;
function start(): Loading {
  const controller = new AbortController();
  const task: Loading = {
    users: 0,
    fetch: controller,
    pending: fetch(new URL("./formola_web_bg.wasm", import.meta.url), {
      integrity,
      credentials: "omit",
      referrerPolicy: "no-referrer",
      redirect: "error",
      signal: controller.signal,
    })
      .then((response) => {
        if (!response.ok || controller.signal.aborted) throw failure("unavailable");
        task.fetch = undefined;
        return init({ module_or_path: response });
      })
      .then(
        () => true,
        () => {
          if (loading === task) loading = undefined;
          return false;
        },
      ),
  };
  return task;
}
const initialize = Effect.scoped(
  Effect.gen(function* () {
    const task = yield* Effect.acquireRelease(
      Effect.sync(() => {
        loading ??= start();
        loading.users++;
        return loading;
      }),
      (task) =>
        Effect.sync(() => {
          if (--task.users === 0 && task.fetch) {
            task.fetch.abort();
            if (loading === task) loading = undefined;
          }
        }),
    );
    if (!(yield* Effect.promise(() => task.pending))) return yield* failure("unavailable");
  }),
);

export function openClient(signal?: AbortSignal): Promise<Result<DeviceClient>> {
  return run(initialize.pipe(Effect.map(client)), signal);
}

// Pure syntax only. Never start a command, network lookup or grant here.
// The host must clear the fragment before loading other application code.
export function parsePrivateLink(input: string) {
  const base = "https://app.formo.la/open#";
  if (typeof input !== "string" || !input.startsWith(base) || input.length !== base.length + 73)
    return undefined;
  const [workspace, issue] = input.slice(base.length).split("/");
  return Schema.is(uuid)(workspace) && Schema.is(uuid)(issue) ? { workspace, issue } : undefined;
}

/** Call synchronously from the trusted landing document, before opening any
 * workspace. Even a rejected fragment must leave the current history entry. */
export function consumePrivateLink() {
  const input = location.href;
  if (!input.includes("#")) return undefined;
  // Let an inability to scrub the address stop startup.
  history.replaceState(null, "", location.pathname);
  return parsePrivateLink(input) ? input : undefined;
}

/** Only a normal local read can establish an actionable navigation target. */
export async function resolvePrivateLink(client: Client, input: string, signal?: AbortSignal) {
  const target = parsePrivateLink(input);
  if (!target || !sessions.has(client)) return undefined;
  const packet = new TextEncoder().encode(
    JSON.stringify({
      v: 2,
      id: "link",
      method: "issue.get",
      params: { issue: target.issue },
    }),
  );
  const result = await client.request(target.workspace, packet, signal);
  return result.ok && result.value.result.issue === target.issue ? target : undefined;
}
