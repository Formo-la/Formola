// Closing an account. It ends this account's access and leaves every workspace
// owned by somebody else, including its roster, as it was.
import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import { atomic, attempt, call, decode, json, one, seconds } from "../../boundary";
import { type Caller, login } from "./sessions";
import { type Admission, discard, idle, inspect, owned } from "./spaces";

interface Services extends Admission {
	COPIES: Fetcher;
}
/** `hold` says until when the account's record has to stay after closing. */
const inventory = S.Struct({ live: S.Boolean, hold: S.Finite });
const draining = "account IN (SELECT owner FROM spaces)";
/** Keep a closed account's record until `hold`, or drop it. A retired workspace
 * keeps its owner's record as well, so that closing frees no place early. */
function retain(sql: SqlStorage, account: string, hold: number, t: number) {
	sql.exec("UPDATE users SET closed=? WHERE account=?", Math.max(hold, 1), account);
	sql.exec(`DELETE FROM users WHERE account=? AND closed<=? AND NOT ${draining}`, account, t);
}
// A roster can still list the departed alias. Without a link the relay refuses
// it, and a sweep only removes links.
function erase(sql: SqlStorage, account: string, hold: number, t: number) {
	sql.exec("DELETE FROM mailbox WHERE ref IN (SELECT ref FROM invites WHERE recipient=?)", account);
	sql.exec("DELETE FROM invites WHERE recipient=?", account);
	sql.exec("DELETE FROM enrollments WHERE account=?", account);
	sql.exec("DELETE FROM links WHERE account=?", account);
	sql.exec("DELETE FROM sessions WHERE account=?", account);
	retain(sql, account, hold, t);
}
/** Closed accounts whose record may go. Ask once more, because an operator may
 * have decided about their copies since. */
export function review(storage: DurableObjectStorage, env: Services, t: number) {
	return Effect.gen(function* () {
		const due = yield* attempt(() =>
			storage.sql
				.exec<{ account: string }>(
					`SELECT account FROM users WHERE closed>0 AND closed<=? AND NOT ${draining} LIMIT 8`,
					t,
				)
				.toArray(),
		);
		yield* Effect.forEach(
			due,
			({ account }) =>
				Effect.gen(function* () {
					const { hold } = yield* decode(inventory, yield* call(env.COPIES, "inventory", { account }));
					yield* atomic(storage, (sql) => {
						// Signing in again opens the account in the meantime.
						if (one(sql, "SELECT 1 FROM users WHERE account=? AND closed>0", account))
							retain(sql, account, hold, t);
					});
				}),
			{ concurrency: 2, discard: true },
		);
	});
}
/** Close only when nothing remains to resolve. Otherwise report it all at once.
 * Nothing revives a retired workspace, so it does not wait for the sweep. */
export function close(
	storage: DurableObjectStorage,
	env: Services,
	{ session, account, t, policy }: Caller,
) {
	return Effect.gen(function* () {
		const states = yield* inspect(env, yield* attempt(() => owned(storage.sql, account)));
		const standing = (sql: SqlStorage, now: number) => {
			const { fresh } = login(sql, session, now, policy);
			const unused = idle(sql, account, t).filter((handle) => states.get(handle) === null);
			const remaining = owned(sql, account).filter(
				(handle) => !unused.includes(handle) && !states.get(handle)?.retired,
			).length;
			return { fresh, unused, remaining };
		};
		const asked = yield* seconds;
		const first = yield* attempt(() => standing(storage.sql, asked));
		const ready = first.fresh && !first.remaining;
		// Ask about copies last. Only a closing that can go ahead also keeps out
		// a new one, whose permit may already be on its way.
		const { live: copies, hold } = yield* decode(
			inventory,
			yield* call(env.COPIES, ready ? "retire" : "inventory", { account }),
		);
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			const { fresh, unused, remaining } = ready ? standing(sql, now) : first;
			if (!fresh || copies || remaining)
				return json({ closed: false, owned: remaining, copies, fresh }, 202);
			for (const handle of unused) discard(sql, handle);
			erase(sql, account, hold, now);
			return json({ closed: true });
		});
	});
}
