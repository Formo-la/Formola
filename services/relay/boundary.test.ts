// Pinned @effect/vitest 4.2.1 marks it.effect unstable. Recheck on each upgrade.
// @effect-diagnostics unstableApiUsage:suggestion
import { expect, it } from "@effect/vitest";
import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import { bytes, decode, digest, parse, serve, slot, stale } from "../boundary";
import { permit } from "../host-schema";

it.effect("rejects amplification and malformed UTF-8", () =>
	Effect.gen(function* () {
		const oversized = yield* Effect.exit(bytes(new Response("abc"), 2));
		expect(Exit.isFailure(oversized)).toBe(true);
		expect(Exit.isFailure(yield* Effect.exit(parse(new Uint8Array([0xc0, 0xaf]))))).toBe(true);
		const result = yield* bytes(new Response("abc"), 3);
		expect(result.byteLength).toEqual(3);
	}),
);
it.effect("fixed-size lowercase credentials, typed failure and safe defects", () =>
	Effect.gen(function* () {
		expect(yield* digest("00".repeat(32))).toBe(
			"66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925",
		);
		expect(Exit.isFailure(yield* Effect.exit(decode(slot, "A".repeat(32))))).toBe(true);
		const rejected = yield* Effect.promise(() => serve(Effect.fail(stale())));
		expect(rejected.status).toBe(409);
		const response = yield* Effect.promise(() => serve(Effect.die("SYNTHETIC")));
		expect(response.status).toBe(503);
		expect(yield* Effect.promise(() => response.text())).not.toContain("SYNTHETIC");
	}),
);
it.effect("metadata-only permits reject accidental content", () =>
	Effect.gen(function* () {
		const a = "ab".repeat(16);
		const meta = {
			slot: a,
			policy: a,
			handle: a + a,
			ref: a + a,
			op: a,
			edition: 0,
			action: "create",
			projection: a + a,
		};
		expect(yield* decode(permit, meta)).toEqual(meta);
		expect(Exit.isFailure(yield* Effect.exit(decode(permit, { ...meta, title: "unwanted" })))).toBe(
			true,
		);
	}),
);
