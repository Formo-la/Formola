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
	untilTomorrow,
} from "../../boundary";
import { authorization, claim, emergency } from "../../host-schema";
import { publish, verify } from "./contract";

interface Env {
	DB: DurableObjectNamespace;
	OPERATOR_DIGEST: string;
	ENABLE: string;
	CONSENT: Fetcher;
	PUBLIC_ORIGIN: string;
	MANAGE_ORIGIN: string;
}
const statement = `
CREATE TABLE IF NOT EXISTS pages(ref TEXT PRIMARY KEY, link TEXT UNIQUE, handle TEXT,account TEXT,device TEXT,edition INTEGER,created INTEGER,updated INTEGER,expires INTEGER,payload TEXT,seq INTEGER);
CREATE UNIQUE INDEX IF NOT EXISTS badge ON pages(handle) WHERE seq IS NOT NULL;
CREATE INDEX IF NOT EXISTS expiry ON pages(expires);
CREATE INDEX IF NOT EXISTS workspace ON pages(handle);
CREATE INDEX IF NOT EXISTS creator ON pages(account);
CREATE TABLE IF NOT EXISTS dead(ref TEXT PRIMARY KEY,removed INTEGER);
CREATE TABLE IF NOT EXISTS receipts(op TEXT PRIMARY KEY,ref TEXT,account TEXT,device TEXT,fingerprint TEXT,response TEXT,at INTEGER);
CREATE TABLE IF NOT EXISTS reports(link TEXT,reason TEXT,at INTEGER,account TEXT,PRIMARY KEY(link,reason));
CREATE TABLE IF NOT EXISTS blocked(account TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS audits(id TEXT PRIMARY KEY,code TEXT,at INTEGER);
CREATE TABLE IF NOT EXISTS spend(owner TEXT,day INTEGER,n INTEGER,PRIMARY KEY(owner,day));
CREATE TABLE IF NOT EXISTS retiring(subject TEXT PRIMARY KEY, until INTEGER);
CREATE TABLE IF NOT EXISTS outage(id INTEGER PRIMARY KEY,at INTEGER);
`;
const report = S.Struct({ link: id, reason: S.Literals(["privacy", "abuse", "illegal", "spam"]) });
const moderation = S.Struct({ link: id, action: S.Literals(["remove", "block", "dismiss"]) });
const inventory = S.Struct({ account: slot });
const retirement = S.Union([inventory, S.Struct({ handle: id })]);
const status = S.Struct({ op: slot, ref: id });
const retained = 86400 * 30;
function charge(sql: SqlStorage, key: string, t: number, max: number) {
	const today = day(t);
	if (Number(one(sql, "SELECT n FROM spend WHERE owner=? AND day=?", key, today)?.n ?? 0) >= max)
		throw limit();
	sql.exec("INSERT INTO spend VALUES(?,?,1) ON CONFLICT(owner,day) DO UPDATE SET n=n+1", key, today);
}
function remove(sql: SqlStorage, ref: string, now: number) {
	sql.exec("DELETE FROM pages WHERE ref=?", ref);
	sql.exec("INSERT OR IGNORE INTO dead VALUES(?,?)", ref, now);
}
/** Until when an account keeps its record after closing. A new one would get
 * around a block, a report that waits for the operator and today's allowance. */
function hold(sql: SqlStorage, account: string, t: number) {
	if (one(sql, "SELECT 1 FROM blocked WHERE account=?", account)) return Number.MAX_SAFE_INTEGER;
	const reported = one(sql, "SELECT MAX(at) at FROM reports WHERE account=?", account)?.at;
	const spent = one(sql, "SELECT 1 FROM spend WHERE owner=? AND day=?", account, day(t));
	return Math.max(reported ? Number(reported) + retained : 0, spent ? t + untilTomorrow(t) : 0);
}
const published = (sql: SqlStorage, account: string) =>
	!!one(sql, "SELECT 1 FROM pages WHERE account=?", account);
function sweep(sql: SqlStorage, t: number) {
	const rows = sql
		.exec("SELECT ref,expires FROM pages WHERE expires<=? ORDER BY expires LIMIT 32", t)
		.toArray();
	for (const item of rows) {
		if (Number(item.expires) <= t - 86400) sql.exec("INSERT OR IGNORE INTO outage VALUES(1,?)", t);
		remove(sql, String(item.ref), t);
	}
	for (const table of ["receipts", "reports", "audits"])
		sql.exec(
			`DELETE FROM ${table} WHERE rowid IN (SELECT rowid FROM ${table} WHERE at<=? LIMIT 256)`,
			t - retained,
		);
	sql.exec("DELETE FROM dead WHERE removed<=?", t - retained);
	sql.exec("DELETE FROM retiring WHERE until<=?", t);
	sql.exec("DELETE FROM spend WHERE day<?", day(t));
}
function maintain(storage: DurableObjectStorage) {
	return Effect.gen(function* () {
		const now = yield* seconds;
		const next = yield* atomic(storage, (sql) => {
			sweep(sql, now);
			return one(sql, "SELECT MIN(expires) value FROM pages WHERE expires IS NOT NULL")?.value;
		});
		if (next) yield* remote(() => storage.setAlarm(Math.max(now + 1, Number(next)) * 1000));
		return json({ swept: true });
	});
}
function cached(sql: SqlStorage, query: typeof status.Type, t: number) {
	const r = one(
		sql,
		"SELECT * FROM receipts WHERE op=? AND ref=? AND at>?",
		query.op,
		query.ref,
		t - retained,
	);
	if (!r) return null;
	return {
		result: JSON.parse(String(r.response)),
		fingerprint: r.fingerprint,
		account: r.account,
		device: r.device,
	};
}
function write(env: Env, storage: DurableObjectStorage, req: Request) {
	return Effect.gen(function* () {
		const input = yield* decode(publish, yield* body(req, 140000));
		const { copy: _copy, ...request } = input;
		const checked = yield* decode(claim, request);
		const payload = yield* verify(input, yield* seconds);
		const proof = yield* decode(authorization, yield* call(env.CONSENT, "consume", checked));
		const { handle, ref, op, action, projection, edition } = input;
		const now = yield* seconds;
		const { account, device, owner } = proof;
		const fingerprint = [action, handle, edition, projection].join(":");
		const fresh = yield* token();
		const reply = yield* atomic(storage, (sql) => {
			if (now >= proof.expires || now < proof.issued) throw denied();
			const prev = cached(sql, input, now);
			if (prev) {
				if (prev.fingerprint !== fingerprint || prev.account !== account || prev.device !== device)
					throw stale();
				return json(prev.result);
			}
			const previous = one(sql, "SELECT * FROM pages WHERE ref=?", ref);
			if (
				previous &&
				(previous.handle !== handle ||
					(previous.expires !== null && Number(previous.expires) <= now) ||
					previous.edition !== edition)
			)
				throw stale();
			if (
				!previous &&
				(edition !== 0 ||
					(action !== "create" && action !== "badge") ||
					one(sql, "SELECT 1 FROM dead WHERE ref=?", ref))
			)
				throw stale();
			const link = String(previous?.link ?? fresh);
			const receipt = (expires: SqlStorageValue) => {
				const result = { op, edition: edition + 1, link, expires, withdrawn: action === "withdraw" };
				sql.exec(
					"INSERT INTO receipts VALUES(?,?,?,?,?,?,?)",
					op,
					ref,
					account,
					device,
					fingerprint,
					JSON.stringify(result),
					now,
				);
				return json(result);
			};
			if (action === "withdraw") {
				if (!previous || (!owner && previous.account !== account)) throw denied();
				remove(sql, ref, now);
				return receipt(null);
			}
			if (
				env.ENABLE !== "open" ||
				one(sql, "SELECT 1 FROM retiring WHERE subject IN (?,?) AND until>?", handle, account, now) ||
				one(sql, "SELECT 1 FROM outage") ||
				one(sql, "SELECT 1 FROM blocked WHERE account=?", account) ||
				one(sql, "SELECT 1 FROM pages WHERE expires<=?", now - 86400)
			)
				throw denied();
			if (
				previous &&
				(previous.device !== device ||
					previous.account !== account ||
					action === "create" ||
					(previous.seq !== null) !== (action === "badge"))
			)
				throw denied();
			charge(sql, "writes", now, 1200);
			const expires =
				payload.ttl === undefined
					? previous
						? (previous.expires ?? null)
						: now + 7 * 86400
					: payload.ttl === null
						? null
						: now + 86400 * payload.ttl;
			if (action === "badge") {
				if (!owner || payload.seq === null) throw denied();
				if (previous) {
					if (
						Number(previous.seq) >= payload.seq ||
						JSON.parse(String(previous.payload)).count === JSON.parse(payload.payload).count
					)
						throw stale();
					if (Number(previous.updated) + 3600 > now) throw limit();
				} else if (one(sql, "SELECT 1 FROM pages WHERE handle=? AND seq IS NOT NULL", handle))
					throw stale();
				charge(sql, `badge:${handle}`, now, 12);
			} else {
				charge(sql, account, now, 20);
				if (
					!previous &&
					(Number(
						one(sql, "SELECT COUNT(*) n FROM pages WHERE account=? AND seq IS NULL", account)?.n,
					) >= 10 ||
						Number(one(sql, "SELECT COUNT(*) n FROM pages WHERE handle=? AND seq IS NULL", handle)?.n) >=
							10)
				)
					throw limit();
			}
			sql.exec(
				"INSERT INTO pages VALUES(?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(ref) DO UPDATE SET edition=excluded.edition,updated=excluded.updated,expires=excluded.expires,payload=excluded.payload,seq=excluded.seq",
				ref,
				link,
				handle,
				account,
				device,
				edition + 1,
				previous?.created ?? now,
				now,
				expires,
				payload.payload,
				payload.seq,
			);
			return receipt(expires);
		});
		yield* maintain(storage);
		return reply;
	});
}
function handler(req: Request, env: Env, storage: DurableObjectStorage) {
	return Effect.gen(function* () {
		const { pathname: path } = new URL(req.url);
		const now = yield* seconds;
		if (path === "/sweep") return yield* maintain(storage);
		if (path === "/remove") {
			const input = yield* decode(emergency, yield* body(req));
			return yield* atomic(storage, (sql) => {
				const page = one(
					sql,
					"SELECT account FROM pages WHERE ref=? AND handle=?",
					input.ref,
					input.handle,
				);
				if (!page || (!input.owner && page.account !== input.account)) throw denied();
				remove(sql, input.ref, now);
				return json({ removed: true });
			});
		}
		if (path === "/retire") {
			const input = yield* decode(retirement, yield* body(req));
			const started = yield* seconds;
			return yield* atomic(storage, (sql) => {
				// A permit could already have been consumed. Fence its final write
				// past both the retirement deadline (15s) and permit lifetime (30s).
				const fence = (subject: string) =>
					sql.exec("INSERT OR REPLACE INTO retiring VALUES(?,?)", subject, started + 60);
				if ("account" in input) {
					const live = published(sql, input.account);
					if (!live) fence(input.account);
					return json({ live, hold: hold(sql, input.account, started) });
				}
				const live = !!one(sql, "SELECT 1 FROM pages WHERE handle=?", input.handle);
				if (!live) fence(input.handle);
				return json({ live });
			});
		}
		if (path === "/inventory") {
			const { account } = yield* decode(inventory, yield* body(req));
			return yield* attempt(() =>
				json({ live: published(storage.sql, account), hold: hold(storage.sql, account, now) }),
			);
		}
		if (path === "/v1/write") return yield* write(env, storage, req);
		if (path === "/v1/status") {
			const query = yield* decode(status, yield* body(req));
			return yield* attempt(() => json({ receipt: cached(storage.sql, query, now)?.result ?? null }));
		}
		if (path === "/v1/report") {
			const r = yield* decode(report, yield* body(req));
			return yield* atomic(storage, (sql) => {
				charge(sql, "reports", now, 250);
				// The author stays with the report, because the page can go first.
				sql.exec(
					"INSERT OR IGNORE INTO reports SELECT link,?,?,account FROM pages WHERE link=? AND (expires IS NULL OR expires>?)",
					r.reason,
					now,
					r.link,
					now,
				);
				return json({ received: true });
			});
		}
		if (path === "/v1/moderate" || path === "/v1/queue") {
			const key = yield* digest(req.headers.get("x-operator") ?? "");
			if (
				!env.OPERATOR_DIGEST ||
				!crypto.subtle.timingSafeEqual(
					new TextEncoder().encode(key),
					new TextEncoder().encode(env.OPERATOR_DIGEST),
				)
			)
				return yield* denied();
			if (path === "/v1/queue") {
				yield* decode(empty, yield* body(req));
				return yield* attempt(() =>
					json({
						reports: storage.sql
							.exec("SELECT link,reason,at FROM reports ORDER BY at LIMIT 50")
							.toArray(),
						overdue: !!one(storage.sql, "SELECT 1 FROM outage"),
					}),
				);
			}
			const r = yield* decode(moderation, yield* body(req));
			return yield* atomic(storage, (sql) => {
				const page = one(sql, "SELECT ref,account FROM pages WHERE link=?", r.link);
				const author = (page ?? one(sql, "SELECT account FROM reports WHERE link=?", r.link))?.account;
				if (author && r.action === "block") sql.exec("INSERT OR IGNORE INTO blocked VALUES(?)", author);
				if (page && r.action !== "dismiss") remove(sql, String(page.ref), now);
				sql.exec("INSERT OR REPLACE INTO audits VALUES(?,?,?)", r.link, r.action, now);
				sql.exec("DELETE FROM reports WHERE link=?", r.link);
				return json({ processed: true });
			});
		}
		const link = path.match(/^\/p\/([a-f0-9]{64})$/)?.[1];
		if (!link) return yield* invalid();
		return yield* atomic(storage, (sql) => {
			charge(sql, "reads", now, 5000);
			const item = one(
				sql,
				"SELECT payload,updated,expires,handle FROM pages WHERE link=? AND (expires IS NULL OR expires>?)",
				link,
				now,
			);
			if (!item) return json({ error: "missing" }, 404);
			charge(sql, "view:" + String(item.handle), now, 200);
			return json({
				fields: JSON.parse(String(item.payload)),
				updated: item.updated,
				expires: item.expires,
			});
		});
	});
}
const db = (env: Env) => env.DB.getByName("publications-v1");
export class Publications extends DurableObject<Env> {
	constructor(ctx: DurableObjectState, env: Env) {
		super(ctx, env);
		ctx.storage.transactionSync(() => {
			ctx.storage.sql.exec(statement);
		});
	}
	fetch(req: Request) {
		return serve(handler(req, this.env, this.ctx.storage), req.signal);
	}
	async alarm() {
		const result = await serve(maintain(this.ctx.storage));
		if (!result.ok) throw new Error("maintenance unavailable");
	}
}
export class Inventory extends WorkerEntrypoint<Env> {
	fetch(req: Request) {
		const env = this.env;
		return serve(
			Effect.gen(function* () {
				if (new URL(req.url).pathname === "/retire") {
					const query = yield* decode(retirement, yield* body(req));
					return yield* remote((signal) => db(env).fetch(post("retire", query, signal)));
				}
				if (new URL(req.url).pathname === "/remove") {
					const query = yield* decode(emergency, yield* body(req));
					return yield* remote((signal) => db(env).fetch(post("remove", query, signal)));
				}
				const query = yield* decode(inventory, yield* body(req));
				return yield* remote((signal) => db(env).fetch(post("inventory", query, signal)));
			}),
			req.signal,
		);
	}
}
export default {
	async fetch(req: Request, env: Env) {
		const url = new URL(req.url);
		const view =
			url.origin === env.PUBLIC_ORIGIN &&
			((req.method === "GET" && /^\/p\/[a-f0-9]{64}$/.test(url.pathname)) ||
				(req.method === "POST" && url.pathname === "/v1/report"));
		const manage =
			url.origin === env.MANAGE_ORIGIN &&
			req.method === "POST" &&
			/^\/v1\/(status|write|queue|moderate)$/.test(url.pathname);
		if (
			env.PUBLIC_ORIGIN === env.MANAGE_ORIGIN ||
			(!view && !manage) ||
			url.search ||
			req.headers.has("cookie") ||
			req.headers.has("authorization") ||
			[...req.headers.keys()].some((header) => header.toLowerCase().startsWith("x-formola-")) ||
			(view && req.headers.has("x-operator")) ||
			(manage && req.headers.has("origin"))
		)
			return json({ error: "denied" }, 403);
		const response = await serve(
			remote((signal) => db(env).fetch(new Request(req, { signal }))),
			req.signal,
		);
		const output = new Response(response.body, response);
		output.headers.set(
			"Content-Security-Policy",
			"default-src 'none'; sandbox; frame-ancestors 'none'; base-uri 'none'",
		);
		output.headers.set("X-Robots-Tag", "noindex, nofollow, noarchive");
		output.headers.set("X-Frame-Options", "DENY");
		return output;
	},
	scheduled(_event: ScheduledController, env: Env) {
		return scheduledSweep(db(env));
	},
};
