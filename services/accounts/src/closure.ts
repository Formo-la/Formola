// Closing an account. It ends this account's access and leaves every workspace
// owned by somebody else, including its roster, as it was.
import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import { atomic, attempt, call, decode, json, seconds } from "../../boundary";
import { type Caller, login } from "./sessions";
import { type Admission, discard, idle, owned, unused } from "./spaces";

interface Services extends Admission {
	COPIES: Fetcher;
}
const inventory = S.Struct({ live: S.Boolean });
// A roster can still list the departed alias. Without a link the relay refuses
// it, and a sweep only removes links.
function erase(sql: SqlStorage, account: string) {
	sql.exec("DELETE FROM mailbox WHERE ref IN (SELECT ref FROM invites WHERE recipient=?)", account);
	sql.exec("DELETE FROM invites WHERE recipient=?", account);
	sql.exec("DELETE FROM links WHERE account=?", account);
	sql.exec("DELETE FROM sessions WHERE account=?", account);
	sql.exec("DELETE FROM users WHERE account=?", account);
}
/** Close only when nothing remains to resolve. Otherwise report it all at once. */
export function close(storage: DurableObjectStorage, env: Services, { session, account, t }: Caller) {
	return Effect.gen(function* () {
		const abandoned = yield* attempt(() => idle(storage.sql, account, t));
		const spare = yield* unused(env, abandoned);
		// Ask about copies last. A write already accepted can still finish meanwhile.
		const { live: copies } = yield* decode(inventory, yield* call(env.COPIES, "inventory", { account }));
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			const { fresh } = login(sql, session, now);
			const released = idle(sql, account, t).filter((handle) => spare.includes(handle));
			const remaining = owned(sql, account) - released.length;
			if (!fresh || copies || remaining)
				return json({ closed: false, owned: remaining, copies, fresh }, 202);
			for (const handle of released) discard(sql, handle);
			erase(sql, account);
			return json({ closed: true });
		});
	});
}
