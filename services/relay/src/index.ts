import { DurableObject, WorkerEntrypoint } from "cloudflare:workers";
import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import {
	atomic,
	attempt,
	body,
	bytes,
	call,
	decode,
	denied,
	digest,
	id,
	invalid,
	json,
	limit,
	one,
	parse,
	post,
	Reject,
	remote,
	seconds,
	serve,
	slot,
	stale,
	token,
	unknown,
} from "../../boundary";
import { acl, claim, identity, permit } from "../../host-schema";
import { debit, execute, initSync } from "./generated/relay";
import module from "./generated/relay_bg.wasm";

interface Env {
	DB: DurableObjectNamespace;
	ACCOUNTS: Fetcher;
}
initSync({ module });
const policy = S.Struct({
	handle: id,
	slot,
	revision: slot,
	expected: S.NullOr(slot),
	enabled: S.Boolean,
	members: S.Boolean,
});
const request = S.Struct({ handle: id });
const scan = S.Struct({ handle: id, sweep: S.optional(S.Boolean) });
const headers = { "Content-Type": "application/octet-stream", "Cache-Control": "no-store" };
function checkSQL(sql: SqlStorage) {
	return !!one(sql, "SELECT 1 FROM sqlite_master WHERE type='table' AND name='records'");
}
function adapter(sql: SqlStorage) {
	return (op: string, key: string, value: Uint8Array) => {
		switch (op) {
			case "get":
				return one(sql, "SELECT value FROM records WHERE key=?", key)?.value ?? null;
			case "set":
				sql.exec(
					"INSERT INTO records VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
					key,
					value,
				);
				return;
			case "delete":
				sql.exec("DELETE FROM records WHERE key=?", key);
				return;
			case "clean":
				return sql.exec(
					"DELETE FROM records WHERE key IN (SELECT key FROM records WHERE key>=? AND key<? LIMIT 128)",
					key,
					`${key}~`,
				).rowsWritten;
			default:
				throw invalid();
		}
	};
}
function decodeAcl(sql: SqlStorage) {
	if (!checkSQL(sql)) return null;
	const row = one(sql, "SELECT value FROM records WHERE key='state'");
	if (!row || !(row.value instanceof ArrayBuffer)) return null;
	const raw = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(row.value));
	if (raw.format !== 1) throw denied();
	return S.decodeUnknownSync(acl)(raw);
}
const consumeSchema = S.Struct({
	permit: id,
	session: id,
	device: slot,
	account: slot,
	policy: slot,
	issued: S.Finite,
});
function charge(sql: SqlStorage, device: string, operation: string, now: number, removed = 0) {
	const retryAfter = debit(device, operation, removed, now, adapter(sql));
	if (retryAfter) throw new Reject({ status: 429, code: "throttled", retryAfter });
}
function policyAction(
	sql: SqlStorage,
	verb: string,
	obj: unknown,
	verified: typeof identity.Type,
	now: number,
	key: string,
) {
	// It waited too long in front of this workspace. That says nothing about access.
	if (now >= verified.deadline) throw unknown();
	const state = decodeAcl(sql);
	if (!state || state.pending || state.retired || state.gen < 1) throw denied();
	const slotProof = (device: string) =>
		state.roster.some(
			(d) =>
				d.alias === verified.alias &&
				d.slot === device &&
				crypto.subtle.timingSafeEqual(
					new TextEncoder().encode(verified.digest),
					new TextEncoder().encode(d.digest),
				),
		);
	const current = one(sql, "SELECT * FROM policy");
	if (verb === "policy") {
		const input = S.decodeUnknownSync(policy, { onExcessProperty: "error" })(obj);
		if (input.slot !== state.owner || !slotProof(input.slot)) throw denied();
		if ((current?.revision ?? null) !== input.expected || input.expected === input.revision)
			throw stale();
		const removed = sql.exec("DELETE FROM permits").rowsWritten;
		charge(sql, input.slot, "policy", now, removed);
		sql.exec(
			"INSERT OR REPLACE INTO policy VALUES(1,?,?,?)",
			input.revision,
			+input.enabled,
			+input.members,
		);
		return json({ revision: input.revision });
	}
	const input = S.decodeUnknownSync(permit, { onExcessProperty: "error" })(obj);
	if (!slotProof(input.slot) || input.policy !== current?.revision) throw denied();
	const owner = input.slot === state.owner;
	if (
		input.action !== "withdraw" &&
		(!current.enabled || (!owner && (!current.members || input.action === "badge")))
	)
		throw denied();
	if (!Number.isSafeInteger(input.edition) || input.edition < 0) throw invalid();
	let removed = 0;
	const last = one(sql, "SELECT * FROM operations WHERE op=?", input.op);
	const fingerprint = JSON.stringify(input);
	if (last) {
		if (last.fingerprint !== fingerprint || Number(last.started) + 86400 <= now) throw stale();
	} else {
		const timestamp = Number.parseInt(input.op.slice(0, 8), 16);
		const referenceTime = Number.parseInt(input.ref.slice(0, 8), 16);
		if (
			timestamp < now - 300 ||
			timestamp > now + 30 ||
			(input.edition === 0 && (referenceTime < now - 300 || referenceTime > now + 30))
		)
			throw stale();
		removed += sql.exec("DELETE FROM operations WHERE started<=?", now - 86400).rowsWritten;
		if (
			Number(one(sql, "SELECT COUNT(*) n FROM operations")?.n) >=
			(input.action === "withdraw" ? 120 : 100)
		)
			throw limit();
		sql.exec("INSERT INTO operations VALUES(?,?,?)", input.op, now, fingerprint);
	}
	removed += sql.exec("DELETE FROM permits WHERE issued<=?", now - 30).rowsWritten;
	charge(sql, input.slot, input.action === "withdraw" ? "withdraw" : "permit", now, removed);
	if (Number(one(sql, "SELECT COUNT(*) n FROM permits")?.n) >= (input.action === "withdraw" ? 32 : 24))
		throw limit();
	sql.exec(
		"INSERT INTO permits VALUES(?,?,?,?,?,?,?,?,?,?,?)",
		key,
		verified.session,
		input.slot,
		verified.account,
		input.policy,
		now,
		input.op,
		input.ref,
		input.action,
		input.edition,
		input.projection,
	);
	return null;
}
function permitRequest(env: Env, req: Request, op: string) {
	return Effect.gen(function* () {
		const obj = yield* body(req);
		const input = op === "policy" ? yield* decode(policy, obj) : yield* decode(permit, obj);
		const auth = yield* authenticate(env, req, input.handle, op);
		return yield* remote((signal) =>
			env.DB.getByName(input.handle).fetch(post(op, { obj: input, auth }, signal)),
		);
	});
}
function consume(env: Env, storage: DurableObjectStorage, req: Request) {
	return Effect.gen(function* () {
		const input = yield* decode(claim, yield* body(req));
		const key = yield* digest(input.permit);
		const row = yield* attempt(() => one(storage.sql, "SELECT * FROM permits WHERE permit=?", key));
		if (!row) return yield* denied();
		const ticket = yield* S.decodeUnknownEffect(consumeSchema)(row).pipe(Effect.mapError(denied));
		const verify = yield* decode(
			identity,
			yield* call(env.ACCOUNTS, "verify", {
				handle: input.handle,
				session: ticket.session,
				op: "consume",
				digest: "",
				ticket: "",
			}).pipe(
				// The publisher holds a permit and no session. This permit is over.
				Effect.mapError((e) => (e.status === 401 ? denied() : e)),
			),
		);
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			const state = decodeAcl(sql);
			const policy = one(sql, "SELECT * FROM policy");
			const current = one(sql, "SELECT * FROM permits WHERE permit=?", key);
			if (
				!current ||
				now >= verify.deadline ||
				!state ||
				state.pending ||
				state.retired ||
				!policy ||
				ticket.account !== verify.account ||
				ticket.policy !== policy.revision ||
				!state.roster.some((d) => d.alias === verify.alias && d.slot === ticket.device) ||
				now >= ticket.issued + 30 ||
				input.op !== current.op ||
				input.ref !== current.ref ||
				input.action !== current.action ||
				input.edition !== current.edition ||
				input.projection !== current.projection
			)
				throw denied();
			charge(sql, ticket.device, input.action === "withdraw" ? "consume-withdraw" : "consume", now);
			sql.exec("DELETE FROM permits WHERE permit=?", key);
			return json({
				account: ticket.account,
				device: ticket.device,
				owner: state.owner === ticket.device,
				issued: ticket.issued,
				expires: ticket.issued + 30,
			});
		});
	});
}
function authenticate(env: Env, req: Request, handle: string, op: string, requestedSlot?: string) {
	return Effect.gen(function* () {
		const session = yield* digest(req.headers.get("x-formola-session") ?? "");
		const credential =
			op === "recovery"
				? ""
				: yield* digest(req.headers.get("authorization")?.match(/^Bearer ([a-f0-9]{64})$/)?.[1] ?? "");
		const ticket = op === "activate" ? yield* digest(req.headers.get("x-formola-ticket") ?? "") : "";
		return yield* decode(
			identity,
			yield* call(env.ACCOUNTS, "verify", {
				handle,
				slot: requestedSlot,
				session,
				digest: credential,
				ticket,
				op,
			}),
		);
	});
}
function transfer(env: Env, req: Request) {
	return Effect.gen(function* () {
		const url = new URL(req.url);
		const op = url.pathname.match(/^\/v1\/([a-z]+)$/)?.[1];
		if (!op || url.search || req.method !== "POST" || req.headers.has("origin")) return yield* invalid();
		if (op === "policy" || op === "permit") return yield* permitRequest(env, req, op);
		if (
			![
				"activate",
				"head",
				"append",
				"read",
				"receipt",
				"pause",
				"transition",
				"transitions",
				"stage",
				"publish",
				"checkpoint",
				"recovery",
				"cleanup",
				"retire",
				"capabilities",
			].includes(op) ||
			req.headers.get("content-type") !== "application/octet-stream"
		)
			return yield* invalid();
		const b = yield* bytes(req, 557060);
		if (op === "capabilities" && !b.length)
			return new Response(execute(op, b, "", () => null).slice(2), { headers });
		if (b.length < 4) return yield* invalid();
		const n = new DataView(b.buffer, b.byteOffset).getUint32(0);
		if (n > 32768 || b.length < n + 4) return yield* invalid();
		const meta = yield* parse(b.subarray(4, 4 + n));
		const { handle } = yield* S.decodeUnknownEffect(request)(meta).pipe(Effect.mapError(invalid));
		const initial =
			op === "activate" || op === "retire"
				? yield* S.decodeUnknownEffect(S.Struct({ slot }))(meta).pipe(Effect.mapError(invalid))
				: undefined;
		const auth = yield* authenticate(env, req, handle, op, initial?.slot);
		return yield* remote((signal) =>
			env.DB.getByName(handle).fetch(`https://object.invalid/${op}`, {
				method: "POST",
				headers: { "x-authority": JSON.stringify(auth) },
				body: b,
				signal,
			}),
		);
	});
}
export default { fetch: (req: Request, env: Env) => serve(transfer(env, req), req.signal) };
function internal(env: Env, req: Request, op: "consume" | "acl") {
	return Effect.gen(function* () {
		const obj = yield* body(req);
		const input = op === "acl" ? yield* decode(scan, obj) : yield* decode(claim, obj);
		return yield* remote((signal) => env.DB.getByName(input.handle).fetch(post(op, input, signal)));
	});
}
export class Acl extends WorkerEntrypoint<Env> {
	fetch(req: Request) {
		return serve(internal(this.env, req, "acl"), req.signal);
	}
}
export class Consume extends WorkerEntrypoint<Env> {
	fetch(req: Request) {
		return serve(internal(this.env, req, "consume"), req.signal);
	}
}
function route(req: Request, storage: DurableObjectStorage, env: Env) {
	return Effect.gen(function* () {
		const op = new URL(req.url).pathname.slice(1);
		if (op === "acl") {
			const check = yield* decode(scan, yield* body(req));
			const now = yield* seconds;
			const result = yield* attempt(() => decodeAcl(storage.sql));
			if (!check.sweep || !result) return json(result);
			const abandoned = !result.gen && !!result.pending && result.pending.start + 86400 <= now;
			if (!abandoned && !result.retired) return json(result);
			// Erasure applies only after a committed retirement or an expired initial stage.
			// The state fence survives until all ciphertext rows are gone.
			return yield* atomic(storage, (sql) => {
				const state = decodeAcl(sql);
				if (
					!state ||
					(!state.retired && (state.gen || !state.pending || state.pending.start + 86400 > now))
				)
					throw stale();
				sql.exec("CREATE TABLE IF NOT EXISTS drain(id INTEGER PRIMARY KEY,started INTEGER)");
				sql.exec("INSERT OR IGNORE INTO drain VALUES(1,?)", now);
				const started = Number(one(sql, "SELECT started FROM drain")?.started);
				if (Math.floor(now / 86400) === Math.floor(started / 86400)) return json(state);
				const del = sql.exec(
					"DELETE FROM records WHERE key IN (SELECT key FROM records WHERE key!='state' LIMIT 128)",
				);
				if (del.rowsWritten >= 128) return json(state);
				sql.exec(
					"DELETE FROM permits;DELETE FROM operations;DELETE FROM policy;DELETE FROM records;DELETE FROM drain;",
				);
				return json(null);
			});
		}
		if (op === "consume") return yield* consume(env, storage, req);
		if (op === "policy" || op === "permit") {
			const input = yield* decode(S.Struct({ obj: S.Unknown, auth: identity }), yield* body(req));
			const secret = yield* token();
			const key = yield* digest(secret);
			const now = yield* seconds;
			return (
				(yield* atomic(storage, (sql) => policyAction(sql, op, input.obj, input.auth, now, key))) ??
				json({ permit: secret, expires: now + 30 })
			);
		}
		const auth = yield* decode(
			identity,
			yield* parse(new TextEncoder().encode(req.headers.get("x-authority") ?? "")),
		);
		const b = yield* bytes(req, 557060);
		const now = yield* seconds;
		return yield* atomic(storage, (sql) => {
			if (now >= auth.deadline) throw unknown();
			if (!checkSQL(sql)) {
				if (!auth.initialize || op !== "activate") throw denied();
				sql.exec("CREATE TABLE records(key TEXT PRIMARY KEY,value BLOB NOT NULL)");
				sql.exec("CREATE TABLE operations(op TEXT PRIMARY KEY,started INTEGER,fingerprint TEXT)");
				sql.exec(
					"CREATE TABLE policy(id INTEGER PRIMARY KEY,revision TEXT,enabled INTEGER,members INTEGER)",
				);
				sql.exec(
					"CREATE TABLE permits(permit TEXT PRIMARY KEY,session TEXT,device TEXT,account TEXT,policy TEXT,issued INTEGER,op TEXT,ref TEXT,action TEXT,edition INTEGER,projection TEXT)",
				);
			}
			const output = execute(
				op,
				b,
				JSON.stringify({ ...auth, session: undefined, account: undefined, deadline: undefined, now }),
				adapter(sql),
			);
			const status = new DataView(output.buffer, output.byteOffset).getUint16(0);
			if (status !== 200) {
				const error = JSON.parse(new TextDecoder().decode(output.slice(2)));
				throw new Reject({ status, code: error.error, retryAfter: error.retryAfter });
			}
			if (op === "transition" || op === "retire") sql.exec("DELETE FROM permits");
			// Devices compare this clock with their own before they empty Trash.
			const date = new Date(now * 1000).toUTCString();
			return new Response(output.subarray(2), { headers: { ...headers, Date: date } });
		});
	});
}
export class Workspace extends DurableObject<Env> {
	fetch(req: Request) {
		return serve(route(req, this.ctx.storage, this.env), req.signal);
	}
}
