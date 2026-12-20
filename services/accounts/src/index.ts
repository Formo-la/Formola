import { DurableObject, WorkerEntrypoint } from "cloudflare:workers";
import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import {
	atomic,
	attempt,
	body,
	call,
	decode,
	denied,
	digest,
	empty,
	id,
	invalid,
	json,
	limit,
	one,
	post,
	remote,
	scheduledSweep,
	seconds,
	serve,
	slot,
	stale,
	token,
} from "../../boundary";
import { acl } from "../../host-schema";
import { pilotSlots } from "./admission";
import { type Settings, signIn } from "./auth";

interface Env extends Settings {
	DB: DurableObjectNamespace;
	ACL: Fetcher;
	COPIES: Fetcher;
	ADMISSION: string;
	PILOT_SLOTS?: string;
}
const statement = `
CREATE TABLE IF NOT EXISTS users(github TEXT PRIMARY KEY,account TEXT UNIQUE,closed INTEGER);
CREATE TABLE IF NOT EXISTS sessions(digest TEXT PRIMARY KEY,account TEXT,issued INTEGER,expires INTEGER);
CREATE TABLE IF NOT EXISTS login(transaction_id TEXT PRIMARY KEY,proof TEXT UNIQUE,csrf TEXT,code TEXT,expires INTEGER,mode TEXT,wait INTEGER,after INTEGER,busy INTEGER DEFAULT 0,account TEXT,revoked INTEGER);
CREATE TABLE IF NOT EXISTS spaces(handle TEXT PRIMARY KEY,owner TEXT,op TEXT,slot TEXT,digest TEXT,expires INTEGER,ticket TEXT,deadline INTEGER,active INTEGER DEFAULT 0,UNIQUE(owner,op));
CREATE TABLE IF NOT EXISTS closing(handle TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS links(account TEXT,handle TEXT,alias TEXT,PRIMARY KEY(account,handle));
CREATE TABLE IF NOT EXISTS invites(handle TEXT PRIMARY KEY,ref TEXT UNIQUE,recipient TEXT,expires INTEGER,applied INTEGER,slot TEXT,digest TEXT);
CREATE TABLE IF NOT EXISTS invite_epoch(ref TEXT PRIMARY KEY REFERENCES invites(ref) ON DELETE CASCADE, gen INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS login_rate(github TEXT, at INTEGER);
CREATE INDEX IF NOT EXISTS login_window ON login_rate(github,at);
CREATE TABLE IF NOT EXISTS mailbox(ref TEXT,author TEXT,seq INTEGER,payload TEXT,PRIMARY KEY(ref,seq));
CREATE TABLE IF NOT EXISTS usage(day INTEGER PRIMARY KEY,n INTEGER);
CREATE TABLE IF NOT EXISTS recovery_reads(handle TEXT PRIMARY KEY,day INTEGER,n INTEGER);
`;
const hw = S.Struct({ handle: id });
const reserve = S.Struct({ op: slot, slot, digest: id });
const confirm = S.Struct({ handle: id, confirmed: S.Literal(true) });
const invite = S.Struct({ handle: id, ref: id, recipient: slot, owner: slot });
const pair = S.Struct({ ref: id, slot, digest: id });
const packet = S.Struct({ ref: id, seq: S.Finite, payload: S.String });
const ref = S.Struct({ ref: id });
const check = S.Struct({
	op: S.String,
	slot: S.optional(slot),
	handle: id,
	digest: S.String,
	ticket: S.String,
	session: id,
});
function login(sql: SqlStorage, session: string, t: number) {
	const row = one(
		sql,
		"SELECT account,issued,expires FROM sessions WHERE digest=? AND expires>?",
		session,
		t,
	);
	if (!row) throw denied();
	return {
		account: String(row.account),
		expires: Number(row.expires),
		freshUntil: Number(row.issued) + 300,
		fresh: t - Number(row.issued) < 300,
	};
}
function trim(sql: SqlStorage, t: number) {
	sql.exec("DELETE FROM login WHERE expires<=?", t);
	sql.exec("DELETE FROM login_rate WHERE at<=?", t - 3600);
	sql.exec("DELETE FROM sessions WHERE expires<=?", t);
	sql.exec("DELETE FROM invites WHERE expires<=?", t);
	sql.exec("DELETE FROM mailbox WHERE ref NOT IN (SELECT ref FROM invites)");
	sql.exec("DELETE FROM usage WHERE day<?", Math.floor(t / 86400));
	sql.exec("DELETE FROM recovery_reads WHERE day<?", Math.floor(t / 86400));
}
function recoveryOwner(sql: SqlStorage, session: string, t: number, handle: string) {
	const { account, fresh } = login(sql, session, t);
	if (!fresh) throw denied();
	const row = one(
		sql,
		"SELECT spaces.slot,links.alias FROM spaces JOIN links USING(handle) WHERE spaces.owner=? AND links.account=? AND spaces.handle=? AND NOT EXISTS(SELECT 1 FROM closing WHERE closing.handle=spaces.handle)",
		account,
		account,
		handle,
	);
	if (!row) throw denied();
	return row;
}
function matchesDigest(expected: SqlStorageValue | undefined, input: string) {
	return (
		typeof expected === "string" &&
		input.length === 64 &&
		crypto.subtle.timingSafeEqual(new TextEncoder().encode(input), new TextEncoder().encode(expected))
	);
}
function gate(sql: SqlStorage, input: typeof check.Type, t: number) {
	const { account, fresh, freshUntil, expires } = login(sql, input.session, t);
	const row = one(
		sql,
		"SELECT alias,spaces.* FROM links JOIN spaces USING(handle) WHERE account=? AND handle=?",
		account,
		input.handle,
	);
	if (!row) throw denied();
	const initialize = input.op === "activate";
	if (
		(initialize || input.op === "retire") &&
		(row.owner !== account || row.slot !== input.slot || !matchesDigest(row.digest, input.digest))
	)
		throw denied();
	if (
		initialize &&
		(row.active ||
			!input.ticket ||
			!matchesDigest(row.ticket, input.ticket) ||
			Number(row.deadline) <= t ||
			Number(row.expires) <= t)
	)
		throw denied();
	const recovery = input.op === "recovery";
	if (recovery && (!fresh || row.owner !== account)) throw denied();
	const admitted = ["none"];
	let deadline = Math.min(
		expires,
		t + 15,
		initialize ? Number(row.deadline) : recovery ? freshUntil : Infinity,
	);
	if (input.op === "transition") {
		const slot = one(
			sql,
			"SELECT gen,alias,slot,digest,invites.expires FROM invites JOIN invite_epoch USING(ref) JOIN links ON links.account=invites.recipient AND links.handle=invites.handle WHERE invites.handle=? AND applied=1 AND expires>?",
			input.handle,
			t,
		);
		if (slot) {
			deadline = Math.min(deadline, Number(slot.expires));
			admitted.push([slot.gen, slot.alias, slot.slot, slot.digest].join(":"));
		}
	}
	return json({
		handle: input.handle,
		deadline,
		alias: row.alias,
		account,
		session: input.session,
		initialize,
		recovery,
		digest: input.digest,
		admitted,
	});
}
const readAcl = (env: Env, handle: string) =>
	Effect.gen(function* () {
		return yield* decode(S.NullOr(acl), yield* call(env.ACL, "acl", { handle }));
	});
function canLink(sql: SqlStorage, account: string) {
	if (Number(one(sql, "SELECT COUNT(*) n FROM links WHERE account=?", account)?.n) >= 8) throw limit();
}
function hasSpace(env: Env, sql: SqlStorage, account?: string) {
	return (
		Number(one(sql, "SELECT COUNT(*) n FROM spaces")?.n) < pilotSlots(env.ADMISSION, env.PILOT_SLOTS) &&
		(!account ||
			(Number(one(sql, "SELECT COUNT(*) n FROM spaces WHERE owner=?", account)?.n) < 2 &&
				Number(one(sql, "SELECT COUNT(*) n FROM links WHERE account=?", account)?.n) < 8))
	);
}
function reconcile(storage: DurableObjectStorage, env: Env, t: number) {
	return Effect.gen(function* () {
		const spaces = yield* atomic(storage, (sql) => {
			trim(sql, t);
			return sql.exec("SELECT handle,owner,expires,active FROM spaces LIMIT 20").toArray();
		});
		yield* Effect.forEach(
			spaces,
			(row) =>
				Effect.gen(function* () {
					const handle = String(row.handle);
					const state = yield* decode(
						S.NullOr(acl),
						yield* call(env.ACL, "acl", { handle, sweep: true }),
					);
					yield* atomic(storage, (sql) => {
						if (!state) {
							if (
								Number(row.expires) + 30 >= t ||
								(row.active === 1 && !one(sql, "SELECT 1 FROM closing WHERE handle=?", handle))
							)
								return;
							sql.exec("DELETE FROM links WHERE handle=?", handle);
							sql.exec("DELETE FROM recovery_reads WHERE handle=?", handle);
							sql.exec("DELETE FROM spaces WHERE handle=?", handle);
							sql.exec("DELETE FROM closing WHERE handle=?", handle);
							return;
						}
						if (state.retired) {
							sql.exec("INSERT OR IGNORE INTO closing VALUES(?)", handle);
							return;
						}
						if (!state.gen) return;
						if (!row.active) sql.exec("UPDATE spaces SET active=1,ticket=NULL WHERE handle=?", handle);
						const invite = one(sql, "SELECT recipient,slot,applied FROM invites WHERE handle=?", handle);
						const links = sql.exec("SELECT account,alias FROM links WHERE handle=?", handle).toArray();
						for (const l of links) {
							if (
								l.account === row.owner ||
								l.account === invite?.recipient ||
								state.roster.some((d) => d.alias === l.alias)
							)
								continue;
							sql.exec("DELETE FROM links WHERE handle=? AND alias=?", handle, l.alias ?? null);
						}
					});
				}),
			{ concurrency: 2, discard: true },
		);
		return json({ swept: true });
	});
}
function closeInvite(sql: SqlStorage, reference: string) {
	sql.exec("DELETE FROM invites WHERE ref=?", reference);
	sql.exec("DELETE FROM mailbox WHERE ref=?", reference);
}
function mailbox(sql: SqlStorage, reference: string, account: string, t: number) {
	const row = one(
		sql,
		"SELECT invites.*,owner,gen FROM invites JOIN invite_epoch USING(ref) JOIN spaces USING(handle) WHERE ref=? AND invites.expires>?",
		reference,
		t,
	);
	if (!row || (row.owner !== account && row.recipient !== account)) throw denied();
	return row;
}
function directory(req: Request, storage: DurableObjectStorage, env: Env) {
	return Effect.gen(function* () {
		const url = new URL(req.url);
		const internal = url.pathname === "/verify";
		const op = url.pathname.substring(4);
		const started = yield* seconds;
		if (internal) {
			const input = yield* decode(check, yield* body(req));
			const now = yield* seconds;
			const proof = yield* attempt(() => gate(storage.sql, input, now));
			if (input.op === "retire") {
				const status = yield* decode(
					S.Struct({ live: S.Boolean }),
					yield* call(env.COPIES, "retire", { handle: input.handle }),
				);
				if (status.live) return yield* denied();
			}
			return proof;
		}
		if (url.pathname === "/sweep") return yield* reconcile(storage, env, started);
		if (!url.pathname.startsWith("/v1/")) return yield* invalid();
		yield* atomic(storage, (sql) => {
			const day = Math.floor(started / 86400);
			if (Number(one(sql, "SELECT n FROM usage WHERE day=?", day)?.n ?? 0) >= 9500) throw limit();
			sql.exec("INSERT INTO usage VALUES(?,1) ON CONFLICT(day) DO UPDATE SET n=n+1", day);
			if (op === "device" || op === "web") trim(sql, started);
		});
		if (["device", "web", "poll", "cancel", "confirm", "callback"].includes(op))
			return yield* signIn(req, storage, env, op);
		const payload = yield* body(req, op === "send" ? 33792 : 32768);
		if (op === "capacity" && !req.headers.has("x-formola-session")) {
			yield* decode(empty, payload);
			return yield* attempt(() => json({ available: hasSpace(env, storage.sql) }));
		}
		const session = yield* digest(req.headers.get("x-formola-session") ?? "");
		const t = yield* seconds;
		const { account } = yield* attempt(() => login(storage.sql, session, t));
		if (op === "recovery-info") {
			const { handle } = yield* decode(hw, payload);
			// Authenticate before touching a workspace. A lost device cannot supply its bearer.
			yield* atomic(storage, (sql) => {
				recoveryOwner(sql, session, t, handle);
				const day = Math.floor(t / 86400);
				const reads = one(sql, "SELECT n FROM recovery_reads WHERE handle=? AND day=?", handle, day);
				if (Number(reads?.n ?? 0) >= 24) throw limit();
				sql.exec(
					"INSERT OR REPLACE INTO recovery_reads VALUES(?,?,?)",
					handle,
					day,
					Number(reads?.n ?? 0) + 1,
				);
			});
			const state = yield* readAcl(env, handle);
			const now = yield* seconds;
			return yield* attempt(() => {
				const owner = recoveryOwner(storage.sql, session, now, handle);
				if (
					!state ||
					state.retired ||
					!Number.isSafeInteger(state.gen) ||
					state.gen < 1 ||
					state.owner !== owner.slot ||
					!state.roster.some((d) => d.slot === owner.slot && d.alias === owner.alias)
				)
					throw denied();
				// gen advances only at publish. Reauthenticate on every subsequent page.
				return json({ gen: state.gen });
			});
		}
		if (op === "remove") {
			const input = yield* decode(S.Struct({ handle: id, ref: id }), payload);
			const owner = yield* attempt(() => {
				if (!login(storage.sql, session, t).fresh) throw denied();
				return !!one(
					storage.sql,
					"SELECT 1 FROM spaces WHERE owner=? AND handle=?",
					account,
					input.handle,
				);
			});
			return json(
				yield* decode(
					S.Struct({ removed: S.Boolean }),
					yield* call(env.COPIES, "remove", { ...input, owner, account }),
				),
			);
		}
		if (op === "reserve") {
			const input = yield* decode(reserve, payload);
			const handle = yield* token();
			const alias = yield* token(16);
			return yield* atomic(storage, (sql) => {
				const old = one(
					sql,
					"SELECT alias,spaces.* FROM spaces JOIN links USING(handle) WHERE spaces.owner=? AND op=? AND links.account=?",
					account,
					input.op,
					account,
				);
				if (old) {
					if (input.slot !== old.slot || input.digest !== old.digest) throw stale();
					return json({ handle: old.handle, alias: old.alias, expires: old.expires });
				}
				if (!hasSpace(env, sql, account)) throw limit();
				canLink(sql, account);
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
		}
		if (op === "initialize") {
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
		}
		if (op === "invite") {
			const request = yield* decode(invite, payload);
			const input = { ...request, ref: yield* digest(request.ref) };
			const proof = yield* digest(
				req.headers.get("authorization")?.match(/^Bearer ([a-f0-9]{64})$/)?.[1] ?? "",
			);
			const state = yield* readAcl(env, input.handle);
			if (
				!state ||
				state.pending ||
				state.retired ||
				!state.gen ||
				state.owner !== input.owner ||
				!state.roster.some((d) => d.slot === state.owner && matchesDigest(d.digest, proof))
			)
				return yield* denied();
			if (state.roster.length >= 8) return yield* limit();
			const alias = yield* token(16);
			const now = yield* seconds;
			return yield* atomic(storage, (sql) => {
				login(sql, session, now);
				trim(sql, now);
				if (
					!one(sql, "SELECT 1 FROM spaces WHERE handle=? AND owner=?", input.handle, account) ||
					!one(sql, "SELECT 1 FROM users WHERE account=? AND closed=0", input.recipient)
				)
					throw denied();
				const active = one(
					sql,
					"SELECT ref,gen FROM invites LEFT JOIN invite_epoch USING(ref) WHERE handle=?",
					input.handle,
				);
				if (active) {
					if (active.gen === state.gen) throw stale();
					closeInvite(sql, String(active.ref));
				}
				const known = one(
					sql,
					"SELECT alias FROM links WHERE account=? AND handle=?",
					input.recipient,
					input.handle,
				);
				if (!known) {
					canLink(sql, input.recipient);
					sql.exec("INSERT INTO links VALUES(?,?,?)", input.recipient, input.handle, alias);
				}
				sql.exec(
					"INSERT INTO invites VALUES(?,?,?,?,0,NULL,NULL)",
					input.handle,
					input.ref,
					input.recipient,
					t + 300,
				);
				sql.exec("INSERT INTO invite_epoch VALUES(?,?)", input.ref, state.gen);
				return json({ alias: known?.alias ?? alias, expires: t + 300 });
			});
		}
		if (["pair", "send", "receive", "abort"].includes(op)) {
			const input =
				op === "pair"
					? { ...(yield* decode(pair, payload)), kind: "pair" as const }
					: op === "send"
						? { ...(yield* decode(packet, payload)), kind: "send" as const }
						: { ...(yield* decode(ref, payload)), kind: "ref" as const };
			const reference = yield* digest(input.ref);
			const original = yield* attempt(() => mailbox(storage.sql, reference, account, t));
			const state = yield* readAcl(env, String(original.handle));
			const now = yield* seconds;
			return yield* atomic(storage, (sql) => {
				login(sql, session, now);
				const r = mailbox(sql, reference, account, now);
				if (r.handle !== original.handle || r.gen !== original.gen) throw denied();
				if (!state || state.retired || state.pending || state.gen !== r.gen) {
					closeInvite(sql, reference);
					return json({ error: "denied", v: 1 }, 403);
				}
				if (op === "abort") {
					closeInvite(sql, reference);
					return json({ ended: true });
				}
				if (input.kind === "pair") {
					if (
						r.recipient !== account ||
						r.applied ||
						state.roster.some((d) => d.slot === input.slot || d.digest === input.digest)
					)
						throw denied();
					sql.exec(
						"UPDATE invites SET slot=?,digest=?,applied=1 WHERE ref=?",
						input.slot,
						input.digest,
						reference,
					);
					return json({
						handle: r.handle,
						alias: one(sql, "SELECT alias FROM links WHERE account=? AND handle=?", account, r.handle)
							?.alias,
					});
				}
				if (!r.applied) throw denied();
				if (input.kind === "send") {
					if (
						!Number.isInteger(input.seq) ||
						input.seq < 0 ||
						input.seq > 23 ||
						!/^([a-f0-9]{2})+$/.test(input.payload) ||
						input.payload.length > 32768
					)
						throw invalid();
					if (Number(one(sql, "SELECT COUNT(*) n FROM mailbox WHERE ref=?", reference)?.n) !== input.seq)
						throw stale();
					sql.exec("INSERT INTO mailbox VALUES(?,?,?,?)", reference, account, input.seq, input.payload);
					return json({ seq: input.seq });
				}
				return json({
					messages: sql
						.exec("SELECT seq,payload FROM mailbox WHERE ref=? ORDER BY seq", reference)
						.toArray(),
				});
			});
		}
		if (op === "release") {
			const { handle } = yield* decode(hw, payload);
			const state = yield* readAcl(env, handle);
			if (state) return yield* denied();
			const now = yield* seconds;
			return yield* atomic(storage, (sql) => {
				login(sql, session, now);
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
				sql.exec("DELETE FROM recovery_reads WHERE handle=?", handle);
				sql.exec("DELETE FROM spaces WHERE handle=?", handle);
				sql.exec("DELETE FROM links WHERE handle=?", handle);
				return json({ released: true });
			});
		}
		yield* decode(empty, payload);
		if (op === "discover") {
			const links = yield* attempt(() =>
				storage.sql.exec("SELECT handle,alias FROM links WHERE account=? LIMIT 8", account).toArray(),
			);
			const candidates = yield* Effect.forEach(
				links,
				({ handle, alias }) =>
					Effect.gen(function* () {
						const state = yield* readAcl(env, String(handle));
						if (!state || state.retired || !state.gen) return null;
						const slots = state.roster
							.filter((d) => d.alias === alias && !state.pending?.added.includes(d.slot))
							.map((d) => ({ slot: d.slot, owner: d.slot === state.owner }));
						if (!slots.length) return null;
						return { handle, alias, slots };
					}),
				{ concurrency: 2 },
			);
			const now = yield* seconds;
			return yield* atomic(storage, (sql) => {
				login(sql, session, now);
				for (const c of candidates)
					if (c && one(sql, "SELECT 1 FROM spaces WHERE handle=? AND active=0", c.handle))
						sql.exec("UPDATE spaces SET active=1,ticket=NULL WHERE handle=?", c.handle);
				return json({ workspaces: candidates.filter(Boolean) });
			});
		}
		if (op === "close") {
			const status = yield* decode(
				S.Struct({ live: S.Boolean }),
				yield* call(env.COPIES, "inventory", { account }),
			);
			if (status.live) return yield* denied();
			const now = yield* seconds;
			return yield* atomic(storage, (sql) => {
				if (!login(sql, session, now).fresh || one(sql, "SELECT 1 FROM links WHERE account=?", account))
					throw denied();
				sql.exec("DELETE FROM sessions WHERE account=?", account);
				sql.exec("DELETE FROM users WHERE account=?", account);
				return json({ closed: true });
			});
		}
		if (op === "signout")
			return yield* atomic(storage, (sql) => {
				sql.exec("DELETE FROM sessions WHERE digest=?", session);
				return json({ signedOut: true });
			});
		if (op === "capacity")
			return yield* attempt(() => json({ available: hasSpace(env, storage.sql, account) }));
		return yield* invalid();
	});
}
export class Directory extends DurableObject<Env> {
	constructor(ctx: DurableObjectState, env: Env) {
		super(ctx, env);
		ctx.storage.transactionSync(() => ctx.storage.sql.exec(statement));
	}
	fetch(req: Request) {
		return serve(directory(req, this.ctx.storage, this.env), req.signal);
	}
}
const db = (env: Env) => env.DB.getByName("directory-v1");
export class Gate extends WorkerEntrypoint<Env> {
	fetch(req: Request) {
		const env = this.env;
		return serve(
			Effect.gen(function* () {
				const data = yield* body(req);
				return yield* remote((signal) => db(env).fetch(post("verify", data, signal)));
			}),
			req.signal,
		);
	}
}
export default {
	fetch(req: Request, env: Env) {
		const path = new URL(req.url).pathname;
		if (
			!path.startsWith("/v1/") ||
			(req.headers.has("origin") && req.headers.get("origin") !== env.APP_ORIGIN)
		)
			return json({ error: "denied" }, 403);
		return serve(
			remote((signal) => db(env).fetch(new Request(req, { signal }))),
			req.signal,
		);
	},
	scheduled(_event: ScheduledController, env: Env) {
		return scheduledSweep(db(env));
	},
};
