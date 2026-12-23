// Pinned @effect/vitest 4.2.1 marks it.effect unstable. Recheck on each upgrade.
// @effect-diagnostics unstableApiUsage:suggestion
import { expect, it } from "@effect/vitest";
import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Layer from "effect/Layer";
import { Platform } from "../boundary";
import { identify, signIn } from "./src/auth";

const config = {
	LOGIN_MODE: "private-device",
	TESTER_IDS: "12,13",
	CLIENT_ID: "test",
	CLIENT_SECRET: "synthetic",
	APP_ORIGIN: "https://app.invalid",
	CALLBACK: "https://accounts.invalid/v1/callback",
};
function layer(calls: string[], profile: object, fail = false) {
	return Layer.succeed(Platform, {
		now: () => 0,
		random: (n) => new Uint8Array(n),
		send: (req: Request) => {
			expect(req.headers.get("Accept-Encoding")).toBe("identity");
			calls.push(req.method);
			return Promise.resolve(
				req.url.endsWith("/access_token")
					? Response.json({ access_token: "ephemeral", scope: "" })
					: req.method === "POST"
						? Response.json({ app: { client_id: "test" }, scopes: [], user: { id: 12 } })
						: req.method === "GET"
							? Response.json(profile)
							: new Response(null, { status: fail ? 500 : 204 }),
			);
		},
	});
}
const verify = (profile: object) =>
	identify(config, "ephemeral", "").pipe(Effect.provide(layer([], { id: 12, ...profile })));
/** A database of one login row that keeps every value written to it. */
function ledger(row: Record<string, SqlStorageValue>) {
	const written: SqlStorageValue[] = [];
	const exec = (query: string, ...values: SqlStorageValue[]) => {
		if (!query.startsWith("SELECT")) written.push(...values);
		const rest = values.values();
		for (const assignment of query.match(/^UPDATE login SET (.*) WHERE/)?.[1].split(",") ?? []) {
			const [column, value] = assignment.split("=");
			row[column] = value === "?" ? (rest.next().value ?? null) : value === "''" ? "" : Number(value);
		}
		return { toArray: () => [query.includes("COUNT(*)") ? { n: 0 } : { ...row }] };
	};
	const storage = { sql: { exec }, transactionSync: (fn: () => unknown) => fn(), sync: async () => {} };
	return { written, storage: storage as unknown as DurableObjectStorage };
}
it.effect("provider scope violations and cross-account responses dispose tokens", () =>
	Effect.gen(function* () {
		const calls: string[] = [];
		for (const scope of ["repo", ""]) {
			const result = yield* identify(config, "ephemeral", scope).pipe(
				Effect.provide(layer(calls, { id: 13 })),
				Effect.exit,
			);
			expect(Exit.isFailure(result)).toBe(true);
		}
		expect(calls).toEqual(["DELETE", "POST", "GET", "DELETE"]);
	}),
);
it.effect("exposes failed revocation without returning the credential", () =>
	Effect.gen(function* () {
		const result = yield* identify(config, "ephemeral", "").pipe(
			Effect.provide(layer([], { id: 12 }, true)),
		);
		expect(result).toEqual({ account: "12", revoked: false });
	}),
);
it.effect("passes on a usable login and name and discards every other profile field", () =>
	Effect.gen(function* () {
		const profile = {
			login: "octo-Cat9",
			name: "  Synthetic Person\n",
			email: "a@invalid.example",
			bio: "x",
		};
		expect(yield* verify(profile)).toEqual({
			account: "12",
			login: "octo-Cat9",
			name: "Synthetic Person",
			revoked: true,
		});
		// Characters outside the basic plane count once.
		for (const name of ["a", "\u{1D4B3}".repeat(80), "\u0627\u0644\u0627\u0633\u0645"])
			expect(yield* verify({ name })).toEqual({ account: "12", name, revoked: true });
		for (const login of ["a", "9", "a-", "a".repeat(39)])
			expect(yield* verify({ login })).toEqual({ account: "12", login, revoked: true });
	}),
);
it.effect("signs in without a login or name that is missing or malformed", () =>
	Effect.gen(function* () {
		const unusable = [
			{},
			...["", " ", "-a", "a_b", "a b", "a\n", "\u00e9", "a".repeat(40), 7, null, ["a"], { a: 1 }].map(
				(login) => ({ login }),
			),
			...[
				"",
				" \t ",
				"a".repeat(81),
				"\u{1D4B3}".repeat(81),
				"a\nb",
				"a\u0007",
				"a\u009f",
				"a\u2028b",
			].map((name) => ({ name })),
			// A lone surrogate breaks strict decoders. A direction control reorders its neighbors.
			...["\ud800", "a\udfff", "\u202ea", "a\u2066b", 7, null, ["a"], { a: 1 }].map((name) => ({
				name,
			})),
		];
		for (const profile of unusable)
			expect(yield* verify(profile)).toEqual({ account: "12", revoked: true });
	}),
);
it.effect("shows the login and name in one poll and never stores them", () =>
	Effect.gen(function* () {
		const calls: string[] = [];
		const transaction = "ab".repeat(32);
		const { written, storage } = ledger({ code: "device", after: 0, wait: 1, busy: 0, mode: "device" });
		const profile = { id: 12, login: "octo-cat", name: "Synthetic Person" };
		const poll = Effect.gen(function* () {
			const request = new Request("https://accounts.invalid/v1/poll", {
				method: "POST",
				headers: { "content-type": "application/json", "x-formola-initiator": transaction },
				body: JSON.stringify({ transaction }),
			});
			const reply = yield* signIn(request, storage, config, "poll");
			return yield* Effect.promise(() => reply.json());
		}).pipe(Effect.provide(layer(calls, profile)));
		expect(yield* poll).toEqual({
			account: "12",
			login: "octo-cat",
			name: "Synthetic Person",
			revoked: true,
		});
		const exchanged = calls.length;
		for (let i = 0; i < 2; i++) expect(yield* poll).toEqual({ account: "12", revoked: true });
		expect(calls).toHaveLength(exchanged);
		expect(written).toContain("12");
		expect(JSON.stringify(written)).not.toMatch(/octo-cat|Synthetic Person/);
	}),
);

it.effect("denies an unlisted provider identity after disposing of its token", () =>
	Effect.gen(function* () {
		const calls: string[] = [];
		const result = yield* identify({ ...config, TESTER_IDS: "13" }, "ephemeral", "").pipe(
			Effect.provide(layer(calls, { id: 12 })),
			Effect.exit,
		);
		expect(Exit.isFailure(result)).toBe(true);
		expect(calls).toEqual(["POST", "GET", "DELETE"]);
	}),
);
