// Pinned @effect/vitest 4.2.1 marks it.effect unstable. Recheck on each upgrade.
// @effect-diagnostics unstableApiUsage:suggestion
import { expect, it } from "@effect/vitest";
import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import { hex, remote } from "../boundary";
import { verify } from "./src/contract";

function check(copy: string) {
	return Effect.gen(function* () {
		const projection = hex(
			new Uint8Array(
				yield* remote(() => crypto.subtle.digest("SHA-256", new TextEncoder().encode(copy))),
			),
		);
		const s = "ab".repeat(16);
		return yield* verify(
			{
				copy,
				projection,
				handle: s + s,
				ref: s + s,
				op: s,
				action: "create",
				permit: s + s,
				edition: 0,
			},
			1,
		);
	});
}
it.effect("title required, reject duplicate keys, private fields and oversized text", () =>
	Effect.gen(function* () {
		const bad = [
			'{"fields":{"description":"x"}}',
			'{"fields":{"title":"a","title":"b"}}',
			'{"fields":{"title":"a","people":[]}}',
			JSON.stringify({ fields: { title: "a", description: "ع".repeat(32768) } }),
		];
		for (const value of bad) expect(Exit.isFailure(yield* Effect.exit(check(value)))).toBe(true);
	}),
);
it.effect("stores only confirmed plaintext projection and preserves Unicode", () =>
	Effect.gen(function* () {
		const fields = { title: "قضية", plan: [{ title: "check", status: "closed" }] };
		const valid = yield* check(JSON.stringify({ fields, ttl: 7 }));
		expect(valid.payload).toBe(JSON.stringify(fields));
		expect(valid.ttl).toEqual(7);
	}),
);
