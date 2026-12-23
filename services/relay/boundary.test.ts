// Pinned @effect/vitest 4.2.1 marks it.effect unstable. Recheck on each upgrade.
// @effect-diagnostics unstableApiUsage:suggestion
import { expect, it } from "@effect/vitest";
import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import { bytes, decode, digest, empty, parse, serve, slot, stale } from "../boundary";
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

it.effect("checks declared length against streamed bytes and releases readers", () =>
	Effect.gen(function* () {
		for (const raw of ["-1", "1, 2", "2", "4", "1.5", "NaN"]) {
			const response = new Response("abc", { headers: { "Content-Length": raw } });
			expect(Exit.isFailure(yield* Effect.exit(bytes(response, 4)))).toBe(true);
			expect(response.body?.locked).toBe(false);
		}
		const stream = new ReadableStream<Uint8Array>({
			start(controller) {
				controller.enqueue(Uint8Array.of(1, 2));
				controller.enqueue(Uint8Array.of(3));
				controller.close();
			},
		});
		expect(yield* bytes(new Response(stream), 4)).toEqual(Uint8Array.of(1, 2, 3));
		expect(stream.locked).toBe(false);
	}),
);

it.effect("requires a closed object on empty commands", () =>
	Effect.gen(function* () {
		expect(yield* decode(empty, {})).toEqual({});
		for (const input of [1, "x", [], { hidden: true }, null]) {
			expect(Exit.isFailure(yield* Effect.exit(decode(empty, input)))).toBe(true);
		}
	}),
);

it.effect("interrupts a stalled body, cancels exactly once and releases the reader", () =>
	Effect.gen(function* () {
		const controller = new AbortController();
		let cancelled = 0;
		const stream = new ReadableStream<Uint8Array>(
			{
				pull() {
					controller.abort();
				},
				cancel() {
					cancelled++;
				},
			},
			{ highWaterMark: 0 },
		);
		const response = yield* Effect.promise(() =>
			serve(bytes(new Response(stream), 16).pipe(Effect.as(new Response(null))), controller.signal),
		);
		expect(response.status).toBe(503);
		expect(cancelled).toBe(1);
		expect(stream.locked).toBe(false);
	}),
);
