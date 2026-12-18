// Local structured values only. The IndexedDB representation has no JSON
// parsing step and cannot encode duplicate property names.
import * as Effect from "effect/Effect";
import * as Schema from "effect/Schema";
import { failure, Platform, strict, uuid } from "./boundary";
import { notify, open, type Projection, transaction } from "./database";

const fields = Schema.Struct({
  v: Schema.Literal(1),
  scheme: Schema.optionalKey(Schema.Literals(["system", "dark"])),
  density: Schema.optionalKey(Schema.Literals(["default", "compact"])),
  motion: Schema.optionalKey(Schema.Literals(["system", "reduce"])),
  face: Schema.optionalKey(Schema.Literals(["default", "system"])),
});
export type Appearance = typeof fields.Type;
export type StoredAppearance = {
  generation: string | null;
  value: Appearance;
  state: "current" | "invalid" | "incompatible";
};
const change = Schema.Struct({
  generation: Schema.NullOr(uuid),
  value: Schema.NullOr(fields),
});
export type AppearanceChange = typeof change.Type;
function read(stored: unknown): StoredAppearance {
  if (stored === undefined) return { generation: null, value: { v: 1 }, state: "current" };
  const obj = typeof stored === "object" && stored !== null ? stored : {};
  const generation = "generation" in obj && Schema.is(uuid)(obj.generation) ? obj.generation : null;
  const value = "value" in obj ? obj.value : undefined;
  if (
    typeof value === "object" &&
    value !== null &&
    "v" in value &&
    typeof value.v === "number" &&
    value.v > 1
  )
    return { generation, value: { v: 1 }, state: "incompatible" };
  if (
    generation &&
    Object.keys(obj).length === 2 &&
    Schema.is(fields)(value) &&
    Object.keys(value).every((k) => Object.hasOwn(fields.fields, k))
  )
    return { generation, value, state: "current" };
  return { generation, value: { v: 1 }, state: "invalid" };
}

// A reset writes an empty override with a fresh generation. This also
// invalidates old writers that had observed an empty database.
export function appearance(cache: Projection, input?: AppearanceChange) {
  return Effect.gen(function* () {
    const update = input === undefined ? undefined : yield* strict(change, input);
    const host = yield* Platform;
    const db = yield* open(host.database, cache);
    return yield* transaction<StoredAppearance>(
      db,
      performance.now() + 5000,
      !!update,
      ({ tx, guard, queue, dispose }) => {
        const store = tx.objectStore("preferences");
        const get = store.get("appearance");
        get.onsuccess = guard(() => {
          const before = read(get.result);
          if (!update) return queue(before);
          if (before.state === "incompatible") throw failure("incompatible");
          if (before.generation !== update.generation) throw failure("stale");
          if (before.state === "invalid" && update.value !== null) throw failure("invalid");
          const stored = {
            generation: host.crypto.randomUUID(),
            value: update.value ?? { v: 1 as const },
          };
          store.put(stored, "appearance");
          dispose((ok) => {
            if (ok) notify();
          });
          queue({ ...stored, state: "current" });
        });
      },
      ["preferences"],
    );
  });
}
