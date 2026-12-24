// Sign-in sessions. The hash of a stored digest names one outside this object.
// Neither the digest nor its name is accepted as a credential.
import * as Effect from "effect/Effect";
import * as Option from "effect/Option";
import * as S from "effect/Schema";
import {
	atomic,
	attempt,
	decode,
	denied,
	digest,
	id,
	json,
	one,
	seconds,
	signedOut,
} from "../../boundary";
import type { Testers } from "./admission";

export function bearerDigest(req: Request) {
	return digest(req.headers.get("authorization")?.match(/^Bearer ([a-f0-9]{64})$/)?.[1] ?? "");
}
export function matchesDigest(expected: SqlStorageValue | undefined, input: string) {
	return (
		typeof expected === "string" &&
		input.length === 64 &&
		crypto.subtle.timingSafeEqual(new TextEncoder().encode(input), new TextEncoder().encode(expected))
	);
}

/** A session verified at `t`. Check it again in any transaction after a remote call. */
export interface Caller {
	policy: Testers;
	session: string;
	account: string;
	t: number;
}
type Place = { digest: string; issued: number; expires: number };
/** Sessions one account can hold at once. */
export const places = 8;
const target = S.Struct({ session: id });

export function login(sql: SqlStorage, session: string, t: number, policy: Testers) {
	const row = one(
		sql,
		"SELECT account,issued,expires,github FROM sessions JOIN users USING(account) WHERE digest=? AND expires>?",
		session,
		t,
	);
	if (!row || !policy.allows(row.github)) throw signedOut();
	return {
		account: String(row.account),
		expires: Number(row.expires),
		freshUntil: Number(row.issued) + 300,
		fresh: t - Number(row.issued) < 300,
	};
}
/** Live sessions of one account, newest first. */
export function live(sql: SqlStorage, account: string, t: number) {
	return sql
		.exec<Place>(
			`SELECT digest,issued,expires FROM sessions WHERE account=? AND expires>? ORDER BY issued DESC,rowid DESC LIMIT ${places}`,
			account,
			t,
		)
		.toArray();
}
/** Everything about a session that may leave this object. */
export const listed = (rows: Place[]) =>
	Effect.forEach(rows, ({ digest: stored, issued, expires }) =>
		Effect.map(digest(stored), (name) => ({ id: name, issued, expires })),
	);
/** Find the stored digest behind a name. Hashing cannot run inside a transaction. */
export const resolve = (rows: Place[], name: string) =>
	Effect.findFirst(rows, (row) => Effect.map(digest(row.digest), (known) => known === name)).pipe(
		Effect.map((row) => Option.getOrUndefined(row)?.digest),
	);
export function sessions(storage: DurableObjectStorage, { session, account, t }: Caller) {
	return Effect.gen(function* () {
		const rows = yield* attempt(() => live(storage.sql, account, t));
		const own = yield* digest(session);
		const all = yield* listed(rows);
		return json({ sessions: all.map((place) => ({ ...place, current: place.id === own })) });
	});
}
/** End another place's session. One that is already gone counts as ended. */
export function revoke(
	storage: DurableObjectStorage,
	{ session, account, t, policy }: Caller,
	payload: unknown,
) {
	return Effect.gen(function* () {
		const input = yield* decode(target, payload);
		const rows = yield* attempt(() => live(storage.sql, account, t));
		const chosen = yield* resolve(rows, input.session);
		// Only signout ends the session that is asking.
		if (chosen === session) return yield* denied();
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			login(sql, session, now, policy);
			if (chosen) sql.exec("DELETE FROM sessions WHERE digest=? AND account=?", chosen, account);
			return json({ revoked: true });
		});
	});
}
