// Pinned @effect/vitest 4.2.1 marks it.effect unstable. Recheck on each upgrade.
// @effect-diagnostics unstableApiUsage:suggestion
import { expect, it } from "@effect/vitest";
import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Layer from "effect/Layer";
import { Platform } from "../boundary";
import { identify } from "./src/auth";

const config = {
	CLIENT_ID: "test",
	CLIENT_SECRET: "synthetic",
	APP_ORIGIN: "https://app.invalid",
	CALLBACK: "https://accounts.invalid/v1/callback",
};
function layer(calls: string[], id: number, fail: boolean) {
	return Layer.succeed(Platform, {
		now: () => 0,
		random: (n) => new Uint8Array(n),
		send: (req: Request) => {
			calls.push(req.method);
			return Promise.resolve(
				req.method === "POST"
					? Response.json({ app: { client_id: "test" }, scopes: [], user: { id: 12 } })
					: req.method === "GET"
						? Response.json({ id })
						: new Response(null, { status: fail ? 500 : 204 }),
			);
		},
	});
}
it.effect("provider scope violations and cross-account responses dispose tokens", () =>
	Effect.gen(function* () {
		const calls: string[] = [];
		for (const scope of ["repo", ""]) {
			const result = yield* identify(config, "ephemeral", scope).pipe(
				Effect.provide(layer(calls, 13, false)),
				Effect.exit,
			);
			expect(Exit.isFailure(result)).toBe(true);
		}
		expect(calls).toEqual(["DELETE", "POST", "GET", "DELETE"]);
	}),
);
it.effect("exposes failed revocation without returning the credential", () =>
	Effect.gen(function* () {
		const result = yield* identify(config, "ephemeral", "").pipe(Effect.provide(layer([], 12, true)));
		expect(result).toEqual({ account: "12", revoked: false });
	}),
);
