import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import {
	atomic,
	attempt,
	body,
	bytes,
	decode,
	denied,
	digest,
	id,
	invalid,
	json,
	limit,
	one,
	Platform,
	parse,
	remote,
	seconds,
	stale,
	token,
	unknown,
} from "../../boundary";
import { type LoginSettings, type Testers, testers } from "./admission";
import { listed, live, places, resolve } from "./sessions";

export interface Settings extends LoginSettings {
	CLIENT_SECRET: string;
}
const login = "https://github.com/login/";
const authorization = "https://api.github.com/applications/";
const storeCookie = "__Host-formola";
const sessionLifetime = 30 * 86400;
const text = S.String;
const flow = S.Struct({ initiator: id });
const check = S.Struct({ transaction: id });
const confirm = S.Struct({ transaction: id, account: text, replace: S.optional(id) });
const codeReply = S.Struct({
	device_code: text,
	user_code: text,
	verification_uri: text,
	expires_in: S.Finite,
	interval: S.Finite,
});
const access = S.Struct({ access_token: text, scope: text });
const self = S.Struct({ id: S.Finite });
// Every other field GitHub returns, an email address included, stops here.
const person = S.Struct({ id: S.Finite, login: S.optional(S.Unknown), name: S.optional(S.Unknown) });
const username = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$/;
// One visible line. A broken surrogate would make the whole reply unreadable
// and a bidirectional control could disguise the text beside it.
const caption = /^[^\p{Cc}\p{Cs}\p{Zl}\p{Zp}\p{Bidi_Control}]{1,80}$/u;
const details = S.Struct({ user: self, app: S.Struct({ client_id: text }), scopes: S.Array(text) });
const authError = S.Struct({ error: text });
const pkce = (s: string) =>
	btoa(String.fromCharCode(...(s.match(/../g)?.map((x) => Number.parseInt(x, 16)) ?? [])))
		.replaceAll("+", "-")
		.replaceAll("/", "_")
		.replaceAll("=", "");
/** Values to show once beside the number that identifies the account. An
 * unusable one is left out and never prevents sign-in. */
function display(profile: typeof person.Type) {
	const name = typeof profile.name === "string" ? profile.name.trim() : "";
	return {
		...(typeof profile.login === "string" && username.test(profile.login)
			? { login: profile.login }
			: {}),
		...(caption.test(name) ? { name } : {}),
	};
}
export function github(url: string, method: string, headers: Record<string, string>, params?: object) {
	return Effect.gen(function* () {
		const platform = yield* Platform;
		const req = yield* attempt(
			() =>
				new Request(url, {
					method,
					headers: {
						Accept: "application/json",
						"Accept-Encoding": "identity",
						"Content-Type": "application/json",
						"User-Agent": "Formola account verification",
						...headers,
					},
					body: params ? JSON.stringify(params) : undefined,
					redirect: "manual",
				}),
		);
		const response = yield* remote((signal) => platform.send(new Request(req, { signal }))).pipe(
			Effect.timeout(4000),
			Effect.mapError(unknown),
		);
		// GitHub refuses, or it cannot answer right now.
		if (!response.ok)
			return yield* response.status < 500 && response.status !== 429 ? denied() : unknown();
		if (method === "DELETE") return null;
		return yield* bytes(response, 65536).pipe(Effect.flatMap(parse));
	});
}
export function identify(env: Settings, credential: string, scope: string) {
	return Effect.gen(function* () {
		const url = `${authorization + env.CLIENT_ID}/token`;
		const auth = { Authorization: `Basic ${btoa(`${env.CLIENT_ID}:${env.CLIENT_SECRET}`)}` };
		const payload = { access_token: credential };
		let revoked = false;
		const verified = yield* Effect.scoped(
			Effect.gen(function* () {
				yield* Effect.addFinalizer(() =>
					github(url, "DELETE", auth, payload).pipe(
						Effect.match({
							onFailure: () => {},
							onSuccess: () => {
								revoked = true;
							},
						}),
					),
				);
				if (scope !== "") return yield* denied();
				const info = yield* S.decodeUnknownEffect(details)(
					yield* github(url, "POST", auth, payload),
				).pipe(Effect.mapError(denied));
				if (info.app.client_id !== env.CLIENT_ID || info.scopes.length !== 0) return yield* denied();
				const profile = yield* S.decodeUnknownEffect(person)(
					yield* github("https://api.github.com/user", "GET", { Authorization: `Bearer ${credential}` }),
				).pipe(Effect.mapError(denied));
				if (
					!Number.isSafeInteger(profile.id) ||
					profile.id < 1 ||
					profile.id !== info.user.id ||
					!testers(env)?.allows(String(profile.id))
				)
					return yield* denied();
				return { account: String(profile.id), ...display(profile) };
			}),
		);
		return { ...verified, revoked };
	});
}
function initiator(req: Request) {
	const secret = req.headers.get("x-formola-initiator") ?? "";
	return digest(secret);
}
function load(sql: SqlStorage, transaction: string, proof: string, now: number) {
	const row = one(
		sql,
		"SELECT * FROM login WHERE transaction_id=? AND proof=? AND expires>?",
		transaction,
		proof,
		now,
	);
	if (!row) throw denied();
	return row;
}
/** Tidy up after a failure or a timeout. The caller hears of that one alone. */
const undo = (storage: DurableObjectStorage, query: string, transaction: string) =>
	Effect.ignore(
		atomic(storage, (sql) => {
			sql.exec(query, transaction);
		}),
	);
/** A sign-in that cannot go on gives back its place among the open ones. */
const drop = (storage: DurableObjectStorage, transaction: string) =>
	undo(storage, "DELETE FROM login WHERE transaction_id=?", transaction);
function context(req: Request, env: Settings) {
	if (req.headers.has("Origin") && req.headers.get("Origin") !== env.APP_ORIGIN) throw denied();
}
function deviceCode(env: Settings) {
	return Effect.gen(function* () {
		const provider = yield* github(`${login}device/code`, "POST", {}, { client_id: env.CLIENT_ID });
		const code = yield* S.decodeUnknownEffect(codeReply)(provider).pipe(Effect.mapError(denied));
		if (
			code.verification_uri !== "https://github.com/login/device" ||
			!Number.isInteger(code.interval) ||
			code.interval < 1 ||
			code.interval > 900 ||
			!Number.isInteger(code.expires_in) ||
			code.expires_in < 1
		)
			return yield* denied();
		return code;
	});
}
function start(
	req: Request,
	storage: DurableObjectStorage,
	env: Settings,
	web: boolean,
	policy: Testers,
) {
	return Effect.gen(function* () {
		const { initiator } = yield* decode(flow, yield* body(req));
		if (
			!env.CLIENT_ID ||
			!env.CLIENT_SECRET ||
			!env.CALLBACK.startsWith("https://") ||
			!env.APP_ORIGIN.startsWith("https://")
		)
			return yield* denied();
		if (web ? req.headers.get("Origin") !== env.APP_ORIGIN : req.headers.has("origin"))
			return yield* denied();
		const now = yield* seconds;
		const transaction = yield* token();
		const verifier = yield* token();
		const csrf = yield* token();
		const csrfHash = yield* digest(csrf);
		const challenge = pkce(
			new Uint8Array(
				yield* remote(() => crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier))),
			).reduce((s, n) => s + n.toString(16).padStart(2, "0"), ""),
		);
		yield* atomic(storage, (sql) => {
			if (
				one(sql, "SELECT 1 FROM login WHERE proof=?", initiator) ||
				Number(one(sql, "SELECT COUNT(*) n FROM login")?.n) >= 64
			)
				throw limit();
			// Bound pre-identity calls as well as open transactions. A cancelled
			// flow or failed provider call does not replenish this allowance.
			if (!policy.web) {
				const hour = Math.floor(now / 3600);
				if (Number(one(sql, "SELECT n FROM device_starts WHERE hour=?", hour)?.n ?? 0) >= 24)
					throw limit((hour + 1) * 3600 - now);
				sql.exec("DELETE FROM device_starts WHERE hour<>?", hour);
				sql.exec("INSERT INTO device_starts VALUES(?,1) ON CONFLICT(hour) DO UPDATE SET n=n+1", hour);
			}
			sql.exec(
				"INSERT INTO login(transaction_id,proof,csrf,code,expires,mode,wait,after) VALUES(?,?,?,?,?,?,0,0)",
				transaction,
				initiator,
				csrfHash,
				web ? verifier : "",
				now + (web ? 600 : 900),
				web ? "web" : "device",
			);
		});
		if (web) {
			const url = new URL(`${login}oauth/authorize`);
			url.search = new URLSearchParams({
				client_id: env.CLIENT_ID,
				redirect_uri: env.CALLBACK,
				state: transaction,
				code_challenge: challenge,
				code_challenge_method: "S256",
			}).toString();
			const res = json({ transaction, url: url.href });
			res.headers.append(
				"Set-Cookie",
				`${storeCookie}=${csrf}; Path=/; Max-Age=600; Secure; HttpOnly; SameSite=Lax`,
			);
			return res;
		}
		const code = yield* deviceCode(env).pipe(Effect.onError(() => drop(storage, transaction)));
		const expires = now + Math.min(code.expires_in, 900);
		yield* atomic(storage, (sql) => {
			load(sql, transaction, initiator, now);
			sql.exec(
				"UPDATE login SET code=?,wait=?,after=?,expires=? WHERE transaction_id=?",
				code.device_code,
				code.interval,
				now + code.interval,
				expires,
				transaction,
			);
		});
		return json({
			transaction,
			code: code.user_code,
			url: code.verification_uri,
			interval: code.interval,
			expires,
		});
	});
}
function exchange(
	req: Request,
	storage: DurableObjectStorage,
	env: Settings,
	callback: boolean,
	policy: Testers,
) {
	return Effect.gen(function* () {
		const url = new URL(req.url);
		const cookie = req.headers
			.get("Cookie")
			?.split("; ")
			.find((s) => s.startsWith(`${storeCookie}=`))
			?.slice(storeCookie.length + 1);
		const proof = callback ? yield* digest(cookie ?? "") : yield* initiator(req);
		const transaction = callback
			? yield* decode(id, url.searchParams.get("state"))
			: (yield* decode(check, yield* body(req))).transaction;
		const now = yield* seconds;
		if (
			callback &&
			(req.method !== "GET" ||
				url.origin + url.pathname !== env.CALLBACK ||
				url.searchParams.getAll("state").length !== 1 ||
				url.searchParams.getAll("code").length !== 1 ||
				!url.searchParams.get("code") ||
				url.searchParams.size !== 2)
		)
			return yield* denied();
		const { row, asking } = yield* atomic(storage, (sql) => {
			const r = callback
				? one(
						sql,
						"SELECT * FROM login WHERE transaction_id=? AND csrf=? AND expires>?",
						transaction,
						proof,
						now,
					)
				: load(sql, transaction, proof, now);
			if (!r || (r.busy && r.mode === "web") || (!r.code && !r.account)) throw denied();
			if ((!policy.web && r.mode !== "device") || (r.account && !policy.allows(r.account)))
				throw denied();
			if (!callback && r.mode === "web" && req.headers.get("origin") !== env.APP_ORIGIN) throw denied();
			// An earlier poll is still asking GitHub. No answer outlasts its time limit,
			// so after that the poll was lost and this one takes over.
			const asking = !!r.busy && now < Number(r.after) + 10;
			if (!callback && (r.account || asking)) return { row: r, asking };
			if (callback !== (r.mode === "web") || r.account) throw denied();
			if (now < Number(r.after)) throw limit();
			sql.exec(
				"UPDATE login SET busy=1,after=? WHERE transaction_id=?",
				now + Number(r.wait),
				transaction,
			);
			return { row: r, asking };
		});
		if (row.account) return json({ account: row.account, revoked: !!row.revoked });
		if (asking) return json({ pending: true, interval: Number(row.wait) }, 202);
		const fields = callback
			? { code: url.searchParams.get("code"), code_verifier: row.code, redirect_uri: env.CALLBACK }
			: { device_code: row.code, grant_type: "urn:ietf:params:oauth:grant-type:device_code" };
		const reply = yield* github(
			`${login}oauth/access_token`,
			"POST",
			{},
			{ client_id: env.CLIENT_ID, client_secret: env.CLIENT_SECRET, ...fields },
		).pipe(
			// Without an answer the code still counts, so the same sign-in can ask again.
			Effect.mapError(unknown),
			Effect.onError(() => undo(storage, "UPDATE login SET busy=0 WHERE transaction_id=?", transaction)),
		);
		const problem = S.decodeUnknownOption(authError)(reply);
		if (problem._tag === "Some") {
			const value = problem.value.error;
			const interval = Number(row.wait) + (value === "slow_down" ? 5 : 0);
			if (!callback && (value === "authorization_pending" || value === "slow_down")) {
				yield* atomic(storage, (sql) => {
					sql.exec(
						"UPDATE login SET busy=0,wait=?,after=? WHERE transaction_id=?",
						interval,
						now + interval,
						transaction,
					);
				});
				return json({ pending: true, interval }, 202);
			}
			yield* drop(storage, transaction);
			return yield* denied();
		}
		// GitHub takes a code once. Without an identity this sign-in is over.
		const profile = yield* S.decodeUnknownEffect(access)(reply).pipe(
			Effect.mapError(denied),
			Effect.flatMap((a) => identify(env, a.access_token, a.scope)),
			Effect.onError(() => drop(storage, transaction)),
		);
		const done = yield* seconds;
		const wait = yield* atomic(storage, (sql) => {
			const same = load(sql, transaction, String(row.proof), done);
			if (same.busy !== 1) throw denied();
			// Sign-out and cancellation cannot replenish the hourly login allowance.
			const recent = one(
				sql,
				"SELECT COUNT(*) n,MIN(at) first FROM login_rate WHERE github=? AND at>?",
				profile.account,
				done - 3600,
			);
			if (Number(recent?.n) >= 5) {
				sql.exec("DELETE FROM login WHERE transaction_id=?", transaction);
				return Number(recent?.first) + 3600 - done;
			}
			sql.exec("INSERT INTO login_rate VALUES(?,?)", profile.account, done);
			sql.exec(
				"UPDATE login SET busy=0,account=?,revoked=?,code='' WHERE transaction_id=?",
				profile.account,
				+profile.revoked,
				transaction,
			);
			return 0;
		});
		if (wait) return yield* limit(wait);
		// Only the row above survives this reply, so later polls repeat the account alone.
		if (!callback) return json(profile);
		return new Response(null, {
			status: 303,
			headers: {
				Location: `${env.APP_ORIGIN}/`,
				"Cache-Control": "no-store",
				"Referrer-Policy": "no-referrer",
				"Set-Cookie": `${storeCookie}=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax`,
			},
		});
	});
}
/** Exchange a verified identity for a session. With every place taken, answer
 * with the list and keep the transaction, so that the same identity can confirm
 * again and name the one to replace. */
function admit(
	req: Request,
	storage: DurableObjectStorage,
	env: Settings,
	policy: Testers,
	{ proof, payload, now }: { proof: string; payload: unknown; now: number },
) {
	return Effect.gen(function* () {
		const input = yield* decode(confirm, payload);
		const secret = yield* token();
		const hashed = yield* digest(secret);
		const key = yield* token(16);
		const verify = (sql: SqlStorage) => {
			const row = load(sql, input.transaction, proof, now);
			if (row.account !== input.account || row.busy || !policy.allows(row.account)) throw denied();
			if (!policy.web && row.mode !== "device") throw denied();
			if (row.mode === "web" && req.headers.get("origin") !== env.APP_ORIGIN) throw denied();
		};
		const held = yield* attempt(() => {
			verify(storage.sql);
			const user = one(storage.sql, "SELECT account FROM users WHERE github=?", input.account);
			return user && input.replace ? live(storage.sql, String(user.account), now) : [];
		});
		const chosen = yield* resolve(held, input.replace ?? "");
		const result = yield* atomic(storage, (sql) => {
			verify(sql);
			sql.exec("INSERT OR IGNORE INTO users VALUES(?,?,0)", input.account, key);
			const user = one(
				sql,
				"SELECT *,account IN (SELECT owner FROM spaces) AS draining FROM users WHERE github=?",
				input.account,
			);
			if (!user) throw denied();
			// Closed, with a retired workspace still draining. The sweep ends this.
			if (user.closed && user.draining) throw stale();
			// Closed, but kept for what closing cannot settle. It opens as it was.
			if (user.closed) sql.exec("UPDATE users SET closed=0 WHERE github=?", input.account);
			const rows = live(sql, String(user.account), now);
			const replaced = rows.find((row) => row.digest === chosen);
			if (rows.length >= places && !replaced) return rows;
			if (replaced) sql.exec("DELETE FROM sessions WHERE digest=?", replaced.digest);
			sql.exec("INSERT INTO sessions VALUES(?,?,?,?)", hashed, user.account, now, now + sessionLifetime);
			sql.exec("DELETE FROM login WHERE transaction_id=?", input.transaction);
			return json({ session: secret, expires: now + sessionLifetime, account: user.account });
		});
		return result instanceof Response ? result : json({ sessions: yield* listed(result) }, 202);
	});
}
export function signIn(req: Request, storage: DurableObjectStorage, env: Settings, op: string) {
	return Effect.gen(function* () {
		const policy = testers(env);
		if (!policy || (!policy.web && (op === "web" || op === "callback" || req.headers.has("origin"))))
			return yield* denied();
		if (op !== "callback") yield* attempt(() => context(req, env));
		if (op === "device" || op === "web") return yield* start(req, storage, env, op === "web", policy);
		if (op === "callback" || op === "poll")
			return yield* exchange(req, storage, env, op === "callback", policy);
		const proof = yield* initiator(req);
		const payload = yield* body(req);
		const now = yield* seconds;
		if (op === "cancel") {
			const { transaction } = yield* decode(check, payload);
			return yield* atomic(storage, (sql) => {
				const row = load(sql, transaction, proof, now);
				if (row.mode === "web" && req.headers.get("origin") !== env.APP_ORIGIN) throw denied();
				sql.exec("DELETE FROM login WHERE transaction_id=?", transaction);
				return json({ canceled: true });
			});
		}
		if (op !== "confirm") return yield* invalid();
		return yield* admit(req, storage, env, policy, { proof, payload, now });
	});
}
