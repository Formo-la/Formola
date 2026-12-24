// Workspace reservations. The relay alone knows whether a handle was ever used.
// Free one only after the relay reports no state and no activation can still arrive.
import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import {
	atomic,
	attempt,
	call,
	decode,
	denied,
	digest,
	full,
	id,
	json,
	one,
	seconds,
	slot,
	stale,
	token,
} from "../../boundary";
import { acl } from "../../host-schema";
import { pilotSlots } from "./admission";
import { type Caller, login, matchesDigest } from "./sessions";

export interface Admission {
	ACL: Fetcher;
	ADMISSION: string;
	PILOT_SLOTS?: string;
}
/** Workspaces one account can own, counting its reservations. */
const ownedLimit = 2;
const request = S.Struct({ op: slot, slot, digest: id });
const confirm = S.Struct({ handle: id, confirmed: S.Literal(true) });
const target = S.Struct({ handle: id });

export const readAcl = (env: Admission, handle: string) =>
	Effect.gen(function* () {
		return yield* decode(S.NullOr(acl), yield* call(env.ACL, "acl", { handle }));
	});
/** Current owner device proof. The account must also own the reservation. */
export function ownerDevice(state: typeof acl.Type, owner: string, proof: string) {
	return (
		state.owner === owner && state.roster.some((d) => d.slot === owner && matchesDigest(d.digest, proof))
	);
}
/** Every workspace an account holds a place for, reservations included. */
export const owned = (sql: SqlStorage, account: string) =>
	sql
		.exec("SELECT handle FROM spaces WHERE owner=?", account)
		.toArray()
		.map((row) => String(row.handle));
export function hasSpace(env: Admission, sql: SqlStorage, account?: string) {
	return (
		Number(one(sql, "SELECT COUNT(*) n FROM spaces")?.n) < pilotSlots(env.ADMISSION, env.PILOT_SLOTS) &&
		(!account ||
			(owned(sql, account).length < ownedLimit &&
				Number(one(sql, "SELECT COUNT(*) n FROM links WHERE account=?", account)?.n) < 8))
	);
}
/** Forget a handle the relay holds nothing for. */
export function discard(sql: SqlStorage, handle: string) {
	for (const table of ["links", "recovery_reads", "spaces", "closing"])
		sql.exec(`DELETE FROM ${table} WHERE handle=?`, handle);
}
/** Own reservations that no ticket can activate any more, oldest first. The
 * relay stops accepting a ticket at its deadline. Take `t` from before the
 * relay was asked and keep the same margin for clock differences as release. */
export function idle(sql: SqlStorage, account: string, t: number) {
	return sql
		.exec(
			"SELECT handle FROM spaces WHERE owner=? AND active=0 AND (ticket IS NULL OR deadline<? OR expires<?) ORDER BY expires,rowid",
			account,
			t - 30,
			t - 30,
		)
		.toArray()
		.map((row) => String(row.handle));
}
/** What the relay holds for each handle, or null. A failed read settles nothing. */
export const inspect = (env: Admission, handles: string[]) =>
	Effect.forEach(
		handles,
		(handle) => Effect.map(readAcl(env, handle), (state) => [handle, state] as const),
		{ concurrency: 2 },
	).pipe(Effect.map((states) => new Map(states)));
/** An exact retry resolves to the reservation its operation already made. */
function earlier(sql: SqlStorage, account: string, input: typeof request.Type) {
	const old = one(
		sql,
		"SELECT alias,spaces.* FROM spaces JOIN links USING(handle) WHERE spaces.owner=? AND op=? AND links.account=?",
		account,
		input.op,
		account,
	);
	if (!old) return null;
	if (input.slot !== old.slot || input.digest !== old.digest) throw stale();
	return { handle: old.handle, alias: old.alias, expires: old.expires };
}
export function reserve(
	storage: DurableObjectStorage,
	env: Admission,
	{ session, account, t, policy }: Caller,
	payload: unknown,
) {
	return Effect.gen(function* () {
		const input = yield* decode(request, payload);
		const handle = yield* token();
		const alias = yield* token(16);
		// An interrupted setup leaves its reservation behind. Only an account that
		// owns its full number has to give one up.
		const abandoned = yield* attempt(() =>
			earlier(storage.sql, account, input) || owned(storage.sql, account).length < ownedLimit
				? []
				: idle(storage.sql, account, t),
		);
		const states = yield* inspect(env, abandoned);
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			login(sql, session, now, policy);
			const old = earlier(sql, account, input);
			if (old) return json(old);
			if (owned(sql, account).length >= ownedLimit) {
				const oldest = idle(sql, account, t).find((candidate) => states.get(candidate) === null);
				if (!oldest) throw full();
				discard(sql, oldest);
			}
			// Without room even now, throwing also restores the discarded reservation.
			if (!hasSpace(env, sql, account)) throw full();
			sql.exec(
				"INSERT INTO spaces(handle,owner,op,slot,digest,expires) VALUES(?,?,?,?,?,?)",
				handle,
				account,
				input.op,
				input.slot,
				input.digest,
				t + 1800,
			);
			sql.exec("INSERT INTO links VALUES(?,?,?)", account, handle, alias);
			return json({ handle, alias, expires: t + 1800 });
		});
	});
}
export function initialize(storage: DurableObjectStorage, { account, t }: Caller, payload: unknown) {
	return Effect.gen(function* () {
		const input = yield* decode(confirm, payload);
		const key = yield* token();
		const hashed = yield* digest(key);
		return yield* atomic(storage, (sql) => {
			const row = one(
				sql,
				"SELECT expires FROM spaces WHERE handle=? AND owner=? AND active=0 AND expires>?",
				input.handle,
				account,
				t,
			);
			if (!row) throw denied();
			const deadline = Math.min(Number(row.expires), t + 300);
			sql.exec("UPDATE spaces SET ticket=?,deadline=? WHERE handle=?", hashed, deadline, input.handle);
			return json({ ticket: key, expires: deadline });
		});
	});
}
export function release(
	storage: DurableObjectStorage,
	env: Admission,
	{ session, account, t, policy }: Caller,
	payload: unknown,
) {
	return Effect.gen(function* () {
		const { handle } = yield* decode(target, payload);
		const state = yield* readAcl(env, handle);
		if (state) return yield* denied();
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			login(sql, session, now, policy);
			if (
				!one(
					sql,
					"SELECT 1 FROM spaces WHERE owner=? AND handle=? AND expires<? AND active=0",
					account,
					handle,
					t - 30,
				)
			)
				throw denied();
			discard(sql, handle);
			return json({ released: true });
		});
	});
}
