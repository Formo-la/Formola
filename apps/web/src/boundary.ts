import * as Cause from "effect/Cause";
import * as Context from "effect/Context";
import * as Data from "effect/Data";
import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Layer from "effect/Layer";
import * as Logger from "effect/Logger";
import * as Option from "effect/Option";
import * as Schema from "effect/Schema";

export const frameLimit = 256 * 1024;

export const transferLimit = 64 * 1024 * 1024;
export const workspaceLimit = 1024 * 1024 * 1024;
export const maxRows = 2_000_000;
const maxDepth = 16;
const id = Schema.String.check(Schema.isPattern(/^[a-zA-Z0-9]{1,64}$/));
export const uuid = Schema.String.check(
  Schema.isPattern(/^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/),
);
const request = Schema.Struct({
  v: Schema.Literal(2),
  id,
  method: Schema.String,
  params: Schema.JsonObject,
  timeoutMs: Schema.optionalKey(
    Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 30_000 })),
  ),
});
export type Request = typeof request.Type;
// A 240-scalar title uses at most 480 UTF-16 code units. Reject malformed
// surrogate pairs before the Wasm encoder can replace them with U+FFFD.
export const setup = Schema.Struct({
  name: Schema.String.check(Schema.isMaxLength(480), Schema.isPattern(/^[^\ud800-\udfff]*$/u)),
});
export const reply = Schema.Struct({ v: Schema.Literal(2), id, result: Schema.JsonObject });
export type Reply = typeof reply.Type;
export type Fault = {
  code: string;
  outcome: "unchanged" | "unknown";
  retryable: boolean;
  recovery: string;
};
export type Result<T> = { ok: true; value: T } | { ok: false; error: Fault };

export class HostError extends Data.TaggedError("HostError")<Fault> {}

export function failure(code: string, unknown = false): HostError {
  return new HostError({
    code,
    outcome: unknown ? "unknown" : "unchanged",
    retryable: !unknown && code === "busy",
    recovery: unknown
      ? "reconcile"
      : code === "busy"
        ? "backoff"
        : code === "absent"
          ? "restore"
          : code === "incompatible"
            ? "update"
            : code === "storage"
              ? "export"
              : "review",
  });
}

export const strict = <A, I>(shape: Schema.Codec<A, I>, value: unknown) =>
  Schema.decodeUnknownEffect(shape)(value, { onExcessProperty: "error" }).pipe(
    Effect.mapError(() => failure("invalid")),
  );

// Run before recursive schema decoding. The original, unmodified UTF-8 bytes
// are subsequently checked by the Rust protocol codec, including duplicate keys.
function shallowEnough(value: unknown, depth = 0): boolean {
  if (value === null || typeof value !== "object") return true;
  if (depth >= maxDepth) return false;
  return Object.values(value).every((child) => shallowEnough(child, depth + 1));
}

export const decode = (source: Uint8Array) =>
  Effect.gen(function* () {
    if (!(source instanceof Uint8Array) || source.length === 0) return yield* failure("invalid");
    if (source.length > frameLimit) return yield* failure("limit");
    const bytes = new Uint8Array(source);
    const value: unknown = yield* Effect.try({
      try: () => JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes)),
      catch: () => failure("invalid"),
    });
    if (!shallowEnough(value)) return yield* failure("limit");
    if (typeof value === "object" && value !== null && "v" in value && value.v !== 2)
      return yield* failure("incompatible");
    const envelope = yield* strict(request, value);
    return { bytes, envelope };
  });

export class Platform extends Context.Service<
  Platform,
  {
    readonly database: IDBFactory | undefined;
    readonly crypto: Crypto;
    readonly storage: StorageManager | undefined;
  }
>()("formola/Browser") {}

export const platform = Layer.effect(
  Platform,
  Effect.try({
    try: () => ({
      get database() {
        try {
          return globalThis.indexedDB;
        } catch {
          return undefined;
        }
      },
      crypto: globalThis.crypto,
      get storage() {
        try {
          return globalThis.navigator.storage;
        } catch {
          return undefined;
        }
      },
    }),
    catch: () => failure("unavailable"),
  }),
);

export const noLogs = Logger.layer([]);

export function classify<A>(exit: Exit.Exit<A, HostError>): Result<A> {
  if (Exit.isSuccess(exit)) return { ok: true, value: exit.value };
  const cause = exit.cause;
  const explicit = Cause.findErrorOption(cause);
  const error = Cause.hasDies(cause)
    ? failure("internal", true)
    : Cause.hasInterruptsOnly(cause)
      ? failure("cancelled", true)
      : !Cause.hasInterrupts(cause) && cause.reasons.length === 1 && Option.isSome(explicit)
        ? explicit.value
        : failure("internal", true);
  const { code, outcome, retryable, recovery } = error;
  return { ok: false, error: { code, outcome, retryable, recovery } };
}

export function deadline<A, R>(work: Effect.Effect<A, HostError, R>, ms: number) {
  return work.pipe(
    Effect.timeoutOrElse({ duration: ms, orElse: () => Effect.fail(failure("timeout", true)) }),
  );
}
