import * as Effect from "effect/Effect";
import * as Schema from "effect/Schema";
import { draft_needs_issue, edit_draft, finished_draft, verified } from "../gen/formola_web.js";
import { faultCodes } from "../gen/version";
import {
  failure,
  frameLimit,
  HostError,
  Platform,
  type Reply,
  type Result,
  reply,
  strict,
  uuid,
} from "./boundary";
import { execute, open, type Projection, transaction } from "./database";

// Decode only routing information. Rust checks the original bytes, including
// duplicate keys, closed command shapes, revision, generation and intent.
const route = Schema.Struct({
  issue: uuid,
  incarnation: uuid,
  action: Schema.String,
  generation: Schema.optionalKey(Schema.NullOr(uuid)),
  op: Schema.optionalKey(uuid),
});
const field = Schema.Literals(["title", "body"]);
const view = Schema.Struct({
  history: Schema.optionalKey(
    Schema.Struct({ items: Schema.Array(Schema.JsonObject), truncated: Schema.Boolean }),
  ),
  generation: Schema.NullOr(uuid),
  draft: Schema.NullOr(
    Schema.Struct({
      base: uuid,
      title: Schema.String,
      body: Schema.String,
      unsaved: Schema.Array(field),
      stale: Schema.Array(field),
      composing: Schema.Array(field),
      // Replies nobody sent yet and comments their author is changing.
      notes: Schema.Array(
        Schema.Struct({
          comment: uuid,
          text: Schema.String,
          over: Schema.optionalKey(Schema.String),
          observed: Schema.optionalKey(Schema.String),
          asked: Schema.optionalKey(Schema.String),
        }),
      ),
      pending: Schema.NullOr(
        Schema.Struct({
          issue: uuid,
          incarnation: uuid,
          op: uuid,
          expected: uuid,
          patch: Schema.Struct({
            title: Schema.optionalKey(Schema.String),
            body: Schema.optionalKey(Schema.String),
          }),
        }),
      ),
      settled: Schema.Boolean,
      group: Schema.optionalKey(
        Schema.Struct({
          session: uuid,
          field,
          before: Schema.String,
          after: Schema.String,
          op: uuid,
          sequence: Schema.String,
        }),
      ),
    }),
  ),
});
export type DraftView = typeof view.Type;
const receiptShape = Schema.Struct({
  workspace: uuid,
  id: uuid,
  kind: Schema.Literal("receipt"),
  data: Schema.Uint8Array,
  digest: Schema.Uint8Array,
});

function lookup(
  cache: Projection,
  workspace: string,
  method: string,
  params: object,
  until: number,
) {
  const packet = new TextEncoder().encode(JSON.stringify({ v: 2, id: "draft", method, params }));
  const job = {
    workspace,
    cache,
    until,
    packet,
    browse: true,
    token: undefined,
    decide: (engine: import("../gen/formola_web.js").Engine) => ({
      raw: engine.execute(packet, "", 0n),
      head: engine.head(),
    }),
  };
  return Effect.gen(function* () {
    const { raw, head } = yield* execute(job).pipe(
      Effect.catchIf(
        (error) => method === "hello" && error.code === "storage",
        () => execute({ ...job, verify: true, browse: false }),
      ),
    );
    const message = yield* strict(reply, JSON.parse(raw));
    return { data: JSON.stringify(message.result), head };
  });
}

// The issue at one state of the workspace. One that no longer exists has none.
type Seen = { data: string; head?: string };

// What stays of an entry with nothing left to save. An entry that still has
// something, or can't be read, stays where it is.
function finished(data: unknown, owner: string, issue: unknown) {
  if (!(data instanceof Uint8Array) || !Schema.is(uuid)(issue)) return;
  try {
    return finished_draft(data, owner, issue);
  } catch (error) {
    if (typeof error === "string" && faultCodes.has(error)) return;
    throw error;
  }
}

export function draft(cache: Projection, workspace: string, source: Uint8Array) {
  return Effect.scoped(
    Effect.gen(function* () {
      const until = performance.now() + 30_000;
      yield* strict(uuid, workspace);
      if (!(source instanceof Uint8Array) || !source.length) return yield* failure("invalid");
      if (source.length > frameLimit) return yield* failure("limit");
      const bytes = new Uint8Array(source);
      const value: unknown = yield* Effect.try({
        try: () => JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes)),
        catch: () => failure("invalid"),
      });
      const cmd = yield* Schema.decodeUnknownEffect(route)(value).pipe(
        Effect.mapError(() => failure("invalid")),
      );
      const host = yield* Platform;
      const key = [workspace, cmd.incarnation, cmd.issue];
      // The index is outside the active-checkpoint count. A history read
      // resolves text only from a currently authorized workspace snapshot.
      const group = (issue: string) => [workspace, "group", cmd.incarnation, issue];
      const archive = group(cmd.issue);
      if (cmd.action === "history") {
        const raw = yield* execute({
          workspace,
          cache,
          until,
          token: undefined,
          packet: bytes,
          review: "history",
          history: { issue: cmd.issue, active: key, retained: archive },
          decide: (_engine, _meta, result) => {
            if (!result) throw failure("internal");
            return result;
          },
        });
        return yield* strict(view, JSON.parse(raw));
      }
      const owner = yield* lookup(
        cache,
        workspace,
        "hello",
        { workspace, maxMinor: 0, require: [] },
        until,
      );
      const install = (issue?: Seen) =>
        // A failed indexed lookup closes its connection. A verified retry
        // may have opened a different one before we reach the private store.
        Effect.flatMap(open(host.database, cache), (db) =>
          transaction<DraftView>(
            db,
            until,
            cmd.action !== "read",
            ({ tx, guard, queue }) => {
              const present = tx.objectStore("workspaces").get(workspace);
              present.onsuccess = guard(() => {
                if (!present.result || present.result.incarnation !== cmd.incarnation)
                  throw failure("stale");
                // Another tab changed the workspace after we looked at the issue.
                if (issue?.head && present.result.head !== issue.head) throw failure("busy");
              });
              // Check receipt and private generation in the same serialization
              // order as workspace commits, including rejection and op reuse.
              const op = cmd.op;
              let proof: Uint8Array | undefined;
              if (op) {
                const evidence = tx.objectStore("records").get([workspace, "receipt", op]);
                evidence.onsuccess = guard(() => {
                  const row: unknown = evidence.result;
                  if (row === undefined) return;
                  if (
                    !Schema.is(receiptShape)(row) ||
                    row.workspace !== workspace ||
                    row.id !== op ||
                    row.data.byteLength > frameLimit ||
                    row.digest.byteLength !== 32 ||
                    !verified(workspace, "receipt", op, row.data, row.digest)
                  )
                    throw failure("storage");
                  proof = row.data;
                });
              }
              const store = tx.objectStore("drafts");
              const retained =
                cmd.action === "input" && cmd.generation === null ? store.get(archive) : undefined;
              const get = store.get(key);
              get.onsuccess = guard(() => {
                const previous: unknown = get.result === undefined ? retained?.result : get.result;
                if (
                  previous !== undefined &&
                  (!(previous instanceof Uint8Array) || previous.length > 512 * 1024)
                )
                  throw failure("storage");
                try {
                  const change = edit_draft(
                    bytes,
                    previous,
                    host.crypto.randomUUID(),
                    owner.data,
                    issue?.data ?? "null",
                    proof,
                  );
                  try {
                    const result: unknown = JSON.parse(change.view());
                    if (!Schema.is(view)(result)) throw failure("storage");
                    const next = change.take();
                    if (next && cmd.action === "discard") {
                      if (next.length) store.put(next, archive);
                      store.delete(key);
                    } else if (next && get.result === undefined) {
                      const range = IDBKeyRange.bound(
                        [workspace, cmd.incarnation],
                        [workspace, cmd.incarnation, []],
                      );
                      const count = store.count(range);
                      count.onsuccess = guard(() => {
                        if (count.result < 64) {
                          store.add(next, key);
                          return;
                        }
                        let room = false;
                        const entries = store.openCursor(range);
                        entries.onsuccess = guard(() => {
                          const entry = entries.result;
                          if (!entry) {
                            if (!room) throw failure("limit");
                            store.add(next, key);
                            return;
                          }
                          const other = Array.isArray(entry.key) ? entry.key[2] : undefined;
                          const index = finished(entry.value, owner.data, other);
                          if (index) {
                            if (index.length) store.put(index, group(String(other)));
                            entry.delete();
                            room = true;
                          }
                          entry.continue();
                        });
                      });
                    } else if (next) store.put(next, key);
                    queue(result);
                  } finally {
                    change.free();
                  }
                } catch (e) {
                  if (typeof e === "string" && faultCodes.has(e)) throw failure(e);
                  throw e;
                }
              });
            },
            ["drafts", "workspaces", "records"],
          ),
        );
      const looks = yield* Effect.try({
        try: () => draft_needs_issue(bytes),
        catch: () => failure("invalid"),
      });
      if (!looks) return yield* install();
      const now = lookup(cache, workspace, "issue.get", { issue: cmd.issue }, until).pipe(
        Effect.catchIf(
          (error) => error.code === "absent",
          () => Effect.succeed<Seen>({ data: "null" }),
        ),
        Effect.flatMap(install),
      );
      if (cmd.action === "read") {
        // Typed text can be read whatever happened to the rest.
        const stored = yield* install();
        return stored.draft ? yield* Effect.orElseSucceed(now, () => stored) : stored;
      }
      return yield* Effect.retry(now, { times: 3, while: (error) => error.code === "busy" });
    }),
  );
}

const trigger = Schema.Struct({
  incarnation: uuid,
  issue: uuid,
  generation: uuid,
  trigger: Schema.Literals(["enter", "blur", "pause", "close"]),
  field,
  now: Schema.String.check(Schema.isMaxLength(20)),
});
export type DraftTrigger = typeof trigger.Type;

const recovery = Schema.Struct({
  incarnation: uuid,
  issue: uuid,
  generation: uuid,
  op: uuid,
  action: Schema.Literals(["reconcile", "retry"]),
});
export type DraftRecovery = typeof recovery.Type;

// Only a new operation armed by this call or an explicitly reviewed
// pending operation may dispatch. A racing edit can
// advance the checkpoint generation during dispatch. Leave that generation
// intact and reconcile the same op instead of clearing the newer text.
export function commit(
  input: DraftTrigger | DraftRecovery,
  edit: (bytes: Uint8Array, cancel: AbortSignal) => Promise<Result<DraftView>>,
  request: (bytes: Uint8Array, cancel: AbortSignal) => Promise<Result<Reply>>,
) {
  return Effect.gen(function* () {
    const params = yield* strict(Schema.Union([trigger, recovery]), input);
    const { crypto } = yield* Platform;
    const op = "action" in params ? params.op : crypto.randomUUID();
    const encode = (value: object) => new TextEncoder().encode(JSON.stringify(value));
    const key = { v: 1, issue: params.issue, incarnation: params.incarnation };
    const command =
      "action" in params ? { ...key, action: "read" } : { v: 1, ...params, action: "submit", op };
    const first = yield* Effect.promise((signal) => edit(encode(command), signal));
    if (!first.ok) return yield* new HostError(first.error);
    const pending = first.value.draft?.pending;
    if ("action" in params) {
      if (first.value.generation !== params.generation || pending?.op !== op)
        return yield* failure("stale");
      // A lookup cannot send a mutation. An absent receipt leaves the
      // checkpoint intact, even when another tab may still be committing.
      if (params.action === "reconcile") {
        const ack = yield* Effect.promise((signal) =>
          edit(
            encode({ ...key, action: "acknowledge", generation: params.generation, op }),
            signal,
          ),
        );
        if (ack.ok) return ack.value;
        if (ack.error.code === "absent" && ack.error.outcome === "unchanged") return first.value;
        return yield* new HostError(ack.error);
      }
    }
    if (!pending || pending.op !== op) return first.value;
    const result = yield* Effect.promise((signal) =>
      request(encode({ v: 2, id: "draft", method: "issue.update", params: pending }), signal),
    );
    if (!result.ok && result.error.outcome === "unknown") return yield* new HostError(result.error);
    const final = yield* Effect.promise((signal) =>
      edit(
        encode({
          v: 1,
          incarnation: params.incarnation,
          issue: params.issue,
          generation: first.value.generation,
          action: result.ok ? "acknowledge" : "rejected",
          op,
        }),
        signal,
      ),
    );
    if (!final.ok)
      return yield* new HostError({
        ...final.error,
        outcome: "unknown",
        retryable: false,
        recovery: "check_draft",
      });
    if (!result.ok) return yield* new HostError(result.error);
    return final.value;
  });
}
