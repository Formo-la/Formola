import { expect, it } from "@effect/vitest";
import * as Effect from "effect/Effect";
import * as Fiber from "effect/Fiber";
import * as Layer from "effect/Layer";
import * as TestClock from "effect/testing/TestClock";
import { classify, deadline, decode, frameLimit, Platform } from "../src/boundary";

it.effect("bounds packets and rejects excess fields before acquisition", () =>
  Effect.gen(function* () {
    const encode = (source: unknown) => new TextEncoder().encode(JSON.stringify(source));
    const input = { v: 2, id: "123", method: "issue.list", params: {} };
    expect((yield* decode(encode(input))).envelope).toEqual(input);
    for (const [packet, code] of [
      [encode({ ...input, caller: "owner" }), "invalid"],
      [encode({ ...input, timeoutMs: 30001 }), "invalid"],
      [encode({ ...input, v: 1 }), "incompatible"],
      [new Uint8Array(frameLimit + 1), "limit"],
      [new Uint8Array([255]), "invalid"],
      [
        encode({
          ...input,
          params: { tooDeep: JSON.parse(`${"[".repeat(32)}0${"]".repeat(32)}`) },
        }),
        "limit",
      ],
    ] as const) {
      const result = classify(yield* Effect.exit(decode(packet)));
      expect(result).toMatchObject({ ok: false, error: { code, outcome: "unchanged" } });
    }
  }),
);

it.effect("release once on deadline, report unknown and preserve defects", () =>
  Effect.gen(function* () {
    let closed = 0;
    const resource = Effect.acquireRelease(Effect.succeed("acquired"), () =>
      Effect.sync(() => {
        closed++;
      }),
    );
    const stalled = Effect.scoped(resource.pipe(Effect.andThen(Effect.never)));
    const fiber = yield* Effect.forkScoped(deadline(stalled, 5));
    yield* TestClock.adjust(6);
    expect(classify(yield* Fiber.await(fiber))).toMatchObject({
      ok: false,
      error: { code: "timeout", outcome: "unknown" },
    });
    expect(closed).toBe(1);
    const interrupted = yield* Effect.forkScoped(stalled);
    yield* Effect.yieldNow;
    yield* Fiber.interrupt(interrupted);
    expect(classify(yield* Fiber.await(interrupted))).toMatchObject({
      ok: false,
      error: { code: "cancelled" },
    });
    expect(closed).toBe(2);
    const result = classify(yield* Effect.exit(Effect.die("secret-sentinel")));
    expect(result).toMatchObject({ ok: false, error: { code: "internal", outcome: "unknown" } });
    expect(JSON.stringify(result)).not.toContain("secret-sentinel");
  }),
);

it.effect("an injected platform failure prevents every operation", () =>
  Effect.gen(function* () {
    const absent = Layer.effect(Platform, Effect.die("no-host"));
    const result = classify(yield* Effect.exit(Effect.provide(Effect.service(Platform), absent)));
    expect(result).toMatchObject({ ok: false, error: { code: "internal" } });
  }),
);
