// One invitation per workspace, carrying a sealed request and a sealed answer.
// No admission here. The owner's cut still needs the existing /invite grant.
import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import {
	atomic,
	attempt,
	decode,
	denied,
	digest,
	full,
	id,
	json,
	one,
	seconds,
	slot,
} from "../../boundary";
import { bearerDigest, type Caller, login, matchesDigest } from "./sessions";
import { type Admission, ownerDevice, readAcl } from "./spaces";

const owner = { handle: id, ticket: id, owner: slot };
const applicant = { handle: id, ticket: id, slot };
const payload = S.String.check(S.isPattern(/^[a-zA-Z0-9_-]{1,12000}$/));
const command = S.Union([
	S.Struct({ ...owner, action: S.Literal("open"), expires: S.Finite }),
	S.Struct({ ...owner, action: S.Literal("inspect") }),
	S.Struct({ ...owner, action: S.Literal("close") }),
	S.Struct({ ...owner, action: S.Literal("deliver"), payload }),
	S.Struct({ ...applicant, action: S.Literal("apply"), ref: id, payload }),
	S.Struct({ ...applicant, action: S.Literal("check") }),
]);

export function enroll(
	req: Request,
	storage: DurableObjectStorage,
	env: Admission,
	{ session, account, policy }: Caller,
	body: unknown,
) {
	return Effect.gen(function* () {
		const input = yield* decode(command, body);
		const { handle, action } = input;
		const ticket = yield* digest(input.ticket);
		const proof = yield* bearerDigest(req);
		const ref = action === "apply" ? yield* digest(input.ref) : null;
		// Require an owner account or invitation before consulting another
		// workspace's relay. Recheck the binding after the network round trip.
		const authorize = (sql: SqlStorage) => {
			if ("owner" in input) {
				if (!one(sql, "SELECT 1 FROM spaces WHERE handle=? AND owner=?", handle, account))
					throw denied();
			} else if (
				!matchesDigest(one(sql, "SELECT ticket FROM enrollments WHERE handle=?", handle)?.ticket, ticket)
			)
				throw denied();
		};
		yield* attempt(() => authorize(storage.sql));
		const state = yield* readAcl(env, handle);
		if (!state || state.retired || !state.gen) return yield* denied();
		if ("owner" in input && !ownerDevice(state, input.owner, proof)) return yield* denied();
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			login(sql, session, now, policy);
			authorize(sql);
			const row = one(
				sql,
				"SELECT enrollments.*,links.alias FROM enrollments LEFT JOIN links USING(handle,account) WHERE enrollments.handle=?",
				handle,
			);
			const same = matchesDigest(row?.ticket, ticket);
			if (action === "open") {
				if (!Number.isSafeInteger(input.expires) || input.expires <= now || input.expires > now + 604800)
					throw denied();
				if (same) {
					if (row.expires !== input.expires) throw denied();
				} else {
					if (state.pending) throw denied();
					if (state.roster.length >= 8) throw full();
					sql.exec(
						"INSERT OR REPLACE INTO enrollments(handle,ticket,expires,gen) VALUES(?,?,?,?)",
						handle,
						ticket,
						input.expires,
						state.gen,
					);
				}
				return json({});
			}
			if (action === "close") {
				if (row && !same) throw denied();
				sql.exec("DELETE FROM enrollments WHERE handle=?", handle);
				return json({});
			}
			if (!same || Number(row.expires) <= now) throw denied();
			const member = state.roster.find(
				(d) => d.slot === row.slot && d.alias === row.alias && matchesDigest(row.digest, d.digest),
			);
			// A membership change ends outstanding invitations. Only the admitted
			// device can still collect its answer, even after signing in again.
			if (row.gen !== state.gen && !member) throw denied();
			if (action === "inspect") return json(row.request ? { payload: row.request } : {});
			if (action === "deliver") {
				if (!member || state.pending) throw denied();
				if (!row.reply) sql.exec("UPDATE enrollments SET reply=? WHERE handle=?", input.payload, handle);
				return json({});
			}
			if (row.request) {
				if (row.account !== account || row.slot !== input.slot || !matchesDigest(row.digest, proof))
					throw denied();
				if (action === "apply" && row.ref !== ref) throw denied();
				return json(action === "check" && row.reply ? { payload: row.reply } : {});
			}
			if (
				action !== "apply" ||
				state.pending ||
				state.roster.some((d) => d.slot === input.slot || matchesDigest(d.digest, proof))
			)
				throw denied();
			// The two sign-ins may be different sessions of the same account.
			// Demand the exact device bearer before consuming the registration.
			const held = one(
				sql,
				"SELECT requests.digest,requests.expires FROM requests JOIN sessions ON requests.session=sessions.digest WHERE account=? AND sessions.expires>? AND ref=? AND slot=? AND requests.expires>? AND (handle IS NULL OR (handle=? AND gen=?))",
				account,
				now,
				ref,
				input.slot,
				now,
				handle,
				state.gen,
			);
			if (!matchesDigest(held?.digest, proof)) throw denied();
			sql.exec(
				"UPDATE enrollments SET account=?,ref=?,slot=?,digest=?,requested=?,request=? WHERE handle=?",
				account,
				ref,
				input.slot,
				proof,
				held.expires,
				input.payload,
				handle,
			);
			sql.exec("DELETE FROM requests WHERE ref=?", ref);
			return json({});
		});
	});
}
