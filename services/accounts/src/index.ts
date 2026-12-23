import { DurableObject, WorkerEntrypoint } from "cloudflare:workers";
import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import {
	atomic,
	attempt,
	body,
	call,
	day,
	decode,
	denied,
	digest,
	empty,
	full,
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
	unknown,
	untilTomorrow,
} from "../../boundary";
import { acl } from "../../host-schema";
import { type Testers, testers } from "./admission";
import { type Settings, signIn } from "./auth";
import { close, review } from "./closure";
import { enroll } from "./enroll";
import { bearerDigest, type Caller, login, matchesDigest, revoke, sessions } from "./sessions";
import {
	type Admission,
	discard,
	hasSpace,
	initialize,
	ownerDevice,
	readAcl,
	release,
	reserve,
} from "./spaces";

interface Env extends Settings, Admission {
	DB: DurableObjectNamespace;
	COPIES: Fetcher;
}
const statement = `
CREATE TABLE IF NOT EXISTS users(github TEXT PRIMARY KEY,account TEXT UNIQUE,closed INTEGER);
CREATE TABLE IF NOT EXISTS sessions(digest TEXT PRIMARY KEY,account TEXT,issued INTEGER,expires INTEGER);
CREATE TABLE IF NOT EXISTS login(transaction_id TEXT PRIMARY KEY,proof TEXT UNIQUE,csrf TEXT,code TEXT,expires INTEGER,mode TEXT,wait INTEGER,after INTEGER,busy INTEGER DEFAULT 0,account TEXT,revoked INTEGER);
CREATE TABLE IF NOT EXISTS spaces(handle TEXT PRIMARY KEY,owner TEXT,op TEXT,slot TEXT,digest TEXT,expires INTEGER,ticket TEXT,deadline INTEGER,active INTEGER DEFAULT 0,UNIQUE(owner,op));
CREATE TABLE IF NOT EXISTS closing(handle TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS links(account TEXT,handle TEXT,alias TEXT,PRIMARY KEY(account,handle));
CREATE TABLE IF NOT EXISTS requests(session TEXT PRIMARY KEY REFERENCES sessions(digest) ON DELETE CASCADE,ref TEXT UNIQUE,slot TEXT,digest TEXT,expires INTEGER,handle TEXT,gen INTEGER);
CREATE TABLE IF NOT EXISTS enrollments(handle TEXT PRIMARY KEY REFERENCES spaces(handle) ON DELETE CASCADE,ticket TEXT NOT NULL,expires INTEGER NOT NULL,gen INTEGER NOT NULL,account TEXT,ref TEXT UNIQUE,slot TEXT,digest TEXT,requested INTEGER,request TEXT,reply TEXT);
CREATE TABLE IF NOT EXISTS invites(handle TEXT PRIMARY KEY,ref TEXT UNIQUE,recipient TEXT,expires INTEGER,applied INTEGER,slot TEXT,digest TEXT);
CREATE TABLE IF NOT EXISTS invite_epoch(ref TEXT PRIMARY KEY REFERENCES invites(ref) ON DELETE CASCADE, gen INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS login_rate(github TEXT, at INTEGER);
CREATE INDEX IF NOT EXISTS login_window ON login_rate(github,at);
CREATE TABLE IF NOT EXISTS mailbox(ref TEXT,author TEXT,seq INTEGER,payload TEXT,PRIMARY KEY(ref,seq));
CREATE TABLE IF NOT EXISTS device_starts(hour INTEGER PRIMARY KEY,n INTEGER);
CREATE TABLE IF NOT EXISTS usage(day INTEGER PRIMARY KEY,n INTEGER);
CREATE TABLE IF NOT EXISTS recovery_reads(handle TEXT PRIMARY KEY,day INTEGER,n INTEGER);
`;
const hw = S.Struct({ handle: id });
const invite = S.Struct({ handle: id, ref: id, recipient: S.optional(slot), owner: slot });
const deviceRequest = S.Struct({ ref: id, slot, digest: id, expires: S.Finite });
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
/** How long an invitation and its mailbox stay open. */
const open = 300;
/** A device that paired in time may still be admitted this much later. Its owner
 * compares the words and seals a new copy only after the exchange. */
const grace = 600;
function trim(sql: SqlStorage, t: number) {
	sql.exec("DELETE FROM login WHERE expires<=?", t);
	sql.exec("DELETE FROM login_rate WHERE at<=?", t - 3600);
	sql.exec("DELETE FROM sessions WHERE expires<=?", t);
	sql.exec("DELETE FROM requests WHERE expires<=?", t);
	sql.exec("DELETE FROM enrollments WHERE expires<=?", t);
	sql.exec("DELETE FROM invites WHERE expires+applied*?<=?", grace, t);
	sql.exec("DELETE FROM mailbox WHERE ref NOT IN (SELECT ref FROM invites WHERE expires>?)", t);
	sql.exec("DELETE FROM usage WHERE day<?", day(t));
	sql.exec("DELETE FROM recovery_reads WHERE day<?", day(t));
}
function recoveryOwner(sql: SqlStorage, session: string, t: number, handle: string, policy: Testers) {
	const { account, fresh } = login(sql, session, t, policy);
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
function gate(sql: SqlStorage, input: typeof check.Type, t: number, policy: Testers) {
	const { account, fresh, freshUntil, expires } = login(sql, input.session, t, policy);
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
			"SELECT gen,alias,slot,digest,invites.expires,github FROM invites JOIN invite_epoch USING(ref) JOIN links ON links.account=invites.recipient AND links.handle=invites.handle JOIN users ON users.account=invites.recipient WHERE invites.handle=? AND applied=1 AND expires>?",
			input.handle,
			t - grace,
		);
		if (slot && policy.allows(slot.github)) {
			deadline = Math.min(deadline, Number(slot.expires) + grace);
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
// Before acceptance only the registering session holds the reservation.
// A sealed claim moves that consent to one workspace until its deadline.
function reservedDevice(sql: SqlStorage, ref: string) {
	return (
		one(
			sql,
			"SELECT account,slot,digest,requested AS expires,handle,gen FROM enrollments WHERE ref=?",
			ref,
		) ??
		one(
			sql,
			"SELECT account,slot,requests.digest,requests.expires,handle,gen FROM requests JOIN sessions ON requests.session=sessions.digest WHERE ref=?",
			ref,
		)
	);
}
function canLink(sql: SqlStorage, account: string) {
	if (Number(one(sql, "SELECT COUNT(*) n FROM links WHERE account=?", account)?.n) >= 8) throw full();
}
/** Bring one workspace in line with what the relay holds. */
function settle(
	storage: DurableObjectStorage,
	env: Env,
	{ handle, owner, expires, active, closing }: Space,
	t: number,
) {
	return Effect.gen(function* () {
		// The relay may forget a workspace only after this object knows that it is
		// closing. An answer lost before that would keep its place taken for good.
		const sweep = !active || !!closing;
		const state = yield* decode(S.NullOr(acl), yield* call(env.ACL, "acl", { handle, sweep }));
		yield* atomic(storage, (sql) => {
			if (!state) {
				if (expires + 30 >= t || !sweep) return;
				discard(sql, handle);
				return;
			}
			if (state.retired) {
				sql.exec("INSERT OR IGNORE INTO closing VALUES(?)", handle);
				sql.exec("DELETE FROM enrollments WHERE handle=?", handle);
				return;
			}
			if (!state.gen) return;
			if (!active) sql.exec("UPDATE spaces SET active=1,ticket=NULL WHERE handle=?", handle);
			const invite = one(sql, "SELECT recipient FROM invites WHERE handle=?", handle);
			const links = sql.exec("SELECT account,alias FROM links WHERE handle=?", handle).toArray();
			for (const l of links) {
				if (
					l.account === owner ||
					l.account === invite?.recipient ||
					state.roster.some((d) => d.alias === l.alias)
				)
					continue;
				sql.exec("DELETE FROM links WHERE handle=? AND alias=?", handle, l.alias ?? null);
			}
		});
	});
}
type Space = { handle: string; owner: string; expires: number; active: number; closing: number };
function reconcile(storage: DurableObjectStorage, env: Env, t: number) {
	return Effect.gen(function* () {
		const spaces = yield* atomic(storage, (sql) => {
			trim(sql, t);
			return sql
				.exec<Space>(
					"SELECT handle,owner,expires,active,handle IN (SELECT handle FROM closing) AS closing FROM spaces LIMIT 20",
				)
				.toArray();
		});
		// One that fails must not hold up the others. The scheduler hears of it.
		const settled = yield* Effect.forEach(
			spaces,
			(space) => Effect.isSuccess(settle(storage, env, space, t)),
			{ concurrency: 2 },
		);
		const released = yield* Effect.isSuccess(review(storage, env, t));
		if (!released || settled.includes(false)) return yield* unknown();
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
/** An invitation admits a device only while the workspace is as it was. */
function admits(
	state: typeof acl.Type | null,
	gen: SqlStorageValue | undefined,
): state is typeof acl.Type {
	return !!state && !state.retired && !state.pending && state.gen === gen;
}
function discover(storage: DurableObjectStorage, env: Env, { session, account, policy }: Caller) {
	return Effect.gen(function* () {
		const links = yield* attempt(() =>
			storage.sql.exec("SELECT handle,alias FROM links WHERE account=? LIMIT 8", account).toArray(),
		);
		const found = yield* Effect.forEach(
			links,
			({ handle, alias }) =>
				Effect.map(readAcl(env, String(handle)), (state) => ({ handle, alias, state })),
			{ concurrency: 2 },
		);
		const workspaces = found.flatMap(({ handle, alias, state }) => {
			if (!state || state.retired || !state.gen) return [];
			const slots = state.roster
				.filter((d) => d.alias === alias && !state.pending?.added.includes(d.slot))
				.map((d) => ({ slot: d.slot, owner: d.slot === state.owner }));
			return slots.length ? [{ handle, alias, slots }] : [];
		});
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			login(sql, session, now, policy);
			for (const { handle } of workspaces)
				if (one(sql, "SELECT 1 FROM spaces WHERE handle=? AND active=0", handle))
					sql.exec("UPDATE spaces SET active=1,ticket=NULL WHERE handle=?", handle);
			// Every invitation comes with a link and a workspace has one at most,
			// so the states read above cover them all.
			const invitations = found.flatMap(({ handle, state }) => {
				const invite = one(
					sql,
					"SELECT invites.expires,gen FROM invites JOIN invite_epoch USING(ref) WHERE handle=? AND recipient=? AND applied=0 AND invites.expires>?",
					handle,
					account,
					now,
				);
				return invite && admits(state, invite.gen) ? [{ handle, expires: invite.expires }] : [];
			});
			return json({ workspaces, invitations });
		});
	});
}
function directory(req: Request, storage: DurableObjectStorage, env: Env) {
	return Effect.gen(function* () {
		const url = new URL(req.url);
		const internal = url.pathname === "/verify";
		const op = url.pathname.substring(4);
		const started = yield* seconds;
		if (url.pathname === "/sweep") return yield* reconcile(storage, env, started);
		const policy = testers(env);
		if (!policy) {
			if (op === "capacity") return json({ available: false });
			return yield* denied();
		}
		if (internal) {
			const input = yield* decode(check, yield* body(req));
			const now = yield* seconds;
			const proof = yield* attempt(() => gate(storage.sql, input, now, policy));
			if (input.op === "retire") {
				const status = yield* decode(
					S.Struct({ live: S.Boolean }),
					yield* call(env.COPIES, "retire", { handle: input.handle }),
				);
				if (status.live) return yield* stale();
			}
			return proof;
		}
		if (!url.pathname.startsWith("/v1/")) return yield* invalid();
		yield* atomic(storage, (sql) => {
			const today = day(started);
			if (Number(one(sql, "SELECT n FROM usage WHERE day=?", today)?.n ?? 0) >= 9500)
				throw limit(untilTomorrow(started));
			sql.exec("INSERT INTO usage VALUES(?,1) ON CONFLICT(day) DO UPDATE SET n=n+1", today);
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
		const { account } = yield* attempt(() => login(storage.sql, session, t, policy));
		const caller = { session, account, t, policy };
		if (op === "recovery-info") {
			const { handle } = yield* decode(hw, payload);
			// Authenticate before touching a workspace. A lost device cannot supply its bearer.
			yield* atomic(storage, (sql) => {
				recoveryOwner(sql, session, t, handle, policy);
				const today = day(t);
				const reads = one(sql, "SELECT n FROM recovery_reads WHERE handle=? AND day=?", handle, today);
				if (Number(reads?.n ?? 0) >= 24) throw limit(untilTomorrow(t));
				sql.exec(
					"INSERT OR REPLACE INTO recovery_reads VALUES(?,?,?)",
					handle,
					today,
					Number(reads?.n ?? 0) + 1,
				);
			});
			const state = yield* readAcl(env, handle);
			const now = yield* seconds;
			return yield* attempt(() => {
				const owner = recoveryOwner(storage.sql, session, now, handle, policy);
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
				if (!login(storage.sql, session, t, policy).fresh) throw denied();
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
		if (op === "revoke") return yield* revoke(storage, caller, payload);
		if (op === "reserve") return yield* reserve(storage, env, caller, payload);
		if (op === "initialize") return yield* initialize(storage, caller, payload);
		if (op === "release") return yield* release(storage, env, caller, payload);
		if (op === "enroll") return yield* enroll(req, storage, env, caller, payload);
		if (op === "request") {
			const input = yield* decode(deviceRequest, payload);
			const reference = yield* digest(input.ref);
			const now = yield* seconds;
			return yield* atomic(storage, (sql) => {
				login(sql, session, now, policy);
				// One opaque request per signed-in session. No device key, name or workspace.
				if (!Number.isSafeInteger(input.expires) || input.expires <= now || input.expires > now + 604800)
					throw denied();
				const held = reservedDevice(sql, reference);
				if (held) {
					if (
						held.account !== account ||
						!matchesDigest(held.digest, input.digest) ||
						held.slot !== input.slot ||
						held.expires !== input.expires
					)
						throw denied();
				} else {
					sql.exec(
						"INSERT OR REPLACE INTO requests(session,ref,slot,digest,expires) VALUES(?,?,?,?,?)",
						session,
						reference,
						input.slot,
						input.digest,
						input.expires,
					);
				}
				return json({ saved: true });
			});
		}
		if (op === "invite") {
			const request = yield* decode(invite, payload);
			const input = { ...request, ref: yield* digest(request.ref) };
			const proof = yield* bearerDigest(req);
			const state = yield* readAcl(env, input.handle);
			if (
				!state ||
				state.pending ||
				state.retired ||
				!state.gen ||
				!ownerDevice(state, input.owner, proof)
			)
				return yield* denied();
			if (state.roster.length >= 8) return yield* full();
			const alias = yield* token(16);
			const now = yield* seconds;
			return yield* atomic(storage, (sql) => {
				login(sql, session, now, policy);
				trim(sql, now);
				// trim() removed expired sessions, invitations and requests.
				const pending = input.recipient === undefined ? reservedDevice(sql, input.ref) : undefined;
				if (
					input.recipient === undefined &&
					(!pending ||
						Number(pending.expires) <= now ||
						(pending.handle !== null &&
							(pending.handle !== input.handle || pending.gen !== state.gen)) ||
						state.roster.some((d) => d.slot === pending.slot || d.digest === pending.digest))
				)
					throw denied();
				const recipient = input.recipient ?? String(pending?.account);

				if (
					!one(sql, "SELECT 1 FROM spaces WHERE handle=? AND owner=?", input.handle, account) ||
					!policy.allows(
						one(sql, "SELECT github FROM users WHERE account=? AND closed=0", recipient)?.github,
					)
				)
					throw denied();
				// The owner's new invitation ends the one before. A workspace has one at most.
				const before = one(sql, "SELECT ref FROM invites WHERE handle=?", input.handle);
				if (before) closeInvite(sql, String(before.ref));
				const known = one(
					sql,
					"SELECT alias FROM links WHERE account=? AND handle=?",
					recipient,
					input.handle,
				);
				if (!known) {
					canLink(sql, recipient);
					sql.exec("INSERT INTO links VALUES(?,?,?)", recipient, input.handle, alias);
				}
				sql.exec(
					"INSERT INTO invites VALUES(?,?,?,?,0,NULL,NULL)",
					input.handle,
					input.ref,
					recipient,
					t + open,
				);
				if (pending) {
					sql.exec(
						"UPDATE invites SET slot=?,digest=?,applied=1 WHERE ref=?",
						pending.slot,
						pending.digest,
						input.ref,
					);
					// A lost reply or cancelled review can retry only this workspace and generation.
					sql.exec("UPDATE requests SET handle=?,gen=? WHERE ref=?", input.handle, state.gen, input.ref);
				}
				sql.exec("INSERT INTO invite_epoch VALUES(?,?)", input.ref, state.gen);
				return json({ alias: known?.alias ?? alias, expires: t + open });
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
				login(sql, session, now, policy);
				const r = mailbox(sql, reference, account, now);
				if (r.handle !== original.handle || r.gen !== original.gen) throw denied();
				if (!admits(state, r.gen)) {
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
						seconds: Number(r.expires) - now,
					});
				}
				if (input.kind === "send") {
					if (!r.applied) throw denied();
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
		yield* decode(empty, payload);
		if (op === "discover") return yield* discover(storage, env, caller);
		if (op === "sessions") return yield* sessions(storage, caller);
		if (op === "close") return yield* close(storage, env, caller);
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
