// Shared transport boundary for isolated Worker packages. No per-request state survives disposal.
import * as Cause from "effect/Cause";
import * as Context from "effect/Context";
import * as Data from "effect/Data";
import * as Effect from "effect/Effect";
import * as Exit from "effect/Exit";
import * as Layer from "effect/Layer";
import * as Logger from "effect/Logger";
import * as S from "effect/Schema";

export class Reject extends Data.TaggedError("Reject")<{
	status: number;
	code: string;
	retryAfter?: number;
}> {}
export const invalid = () => new Reject({ status: 400, code: "invalid" });
export const denied = () => new Reject({ status: 403, code: "denied" });
export const stale = () => new Reject({ status: 409, code: "stale" });
export const limit = () => new Reject({ status: 429, code: "throttled" });
export const unknown = () => new Reject({ status: 503, code: "unknown" });
export class Platform extends Context.Service<
	Platform,
	{
		now: () => number;
		random: (size: number) => Uint8Array;
		send: (req: Request) => Promise<Response>;
	}
>()("formola/Platform") {}
export const Live = Layer.succeed(Platform, {
	now: () => Date.now(),
	random: (size: number) => crypto.getRandomValues(new Uint8Array(size)),
	send: (req: Request) => fetch(req),
});
export const seconds = Effect.map(Platform, (p) => Math.floor(p.now() / 1000));
export const hex = (a: Uint8Array) => Array.from(a, (x) => x.toString(16).padStart(2, "0")).join("");
export const token = (n = 32) => Effect.map(Platform, (p) => hex(p.random(n)));
export const id = S.String.check(S.isPattern(/^[a-f0-9]{64}$/));
export const slot = S.String.check(S.isPattern(/^[a-f0-9]{32}$/));
export const attempt = <T>(fn: () => T) =>
	Effect.try({ try: fn, catch: (e) => (e instanceof Reject ? e : unknown()) });
export const remote = <T>(fn: (signal: AbortSignal) => Promise<T>) =>
	Effect.tryPromise({ try: fn, catch: () => unknown() });
export const digest = (s: string) =>
	Effect.gen(function* () {
		if (!/^[0-9a-f]{64}$/.test(s)) return yield* denied();
		const bytes = new Uint8Array(32);
		for (let i = 0; i < 32; i++) bytes[i] = Number.parseInt(s.slice(i * 2, i * 2 + 2), 16);
		return hex(new Uint8Array(yield* remote(() => crypto.subtle.digest("SHA-256", bytes))));
	});
export const bytes = (req: Request | Response, max: number) =>
	Effect.scoped(
		Effect.gen(function* () {
			if (req.headers.has("content-encoding") || Number(req.headers.get("content-length")) > max)
				return yield* invalid();
			const stream = req.body;
			if (!stream) return new Uint8Array(0);
			const reader = yield* Effect.acquireRelease(
				attempt(() => stream.getReader()),
				(r) => remote(() => r.cancel()).pipe(Effect.timeout(250), Effect.orDie),
			);
			const result = new Uint8Array(max);
			let pos = 0;
			while (true) {
				const part = yield* remote(() => reader.read());
				if (part.done) break;
				if (part.value.byteLength > max - pos) return yield* invalid();
				result.set(part.value, pos);
				pos += part.value.byteLength;
			}
			return result.slice(0, pos);
		}),
	);
export const parse = (a: Uint8Array) =>
	Effect.try({
		try: (): unknown => JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(a)),
		catch: invalid,
	});
export const decode = <A, I>(schema: S.Codec<A, I>, value: unknown) =>
	S.decodeUnknownEffect(schema, { onExcessProperty: "error" })(value).pipe(Effect.mapError(invalid));
export function body(req: Request, max = 32768) {
	if (
		req.method !== "POST" ||
		req.headers.get("content-type") !== "application/json" ||
		new URL(req.url).search
	)
		return Effect.fail(invalid());
	return bytes(req, max).pipe(Effect.flatMap(parse));
}
export function json(value: unknown, status = 200) {
	return Response.json(value, {
		status,
		headers: {
			"Cache-Control": "no-store",
			"X-Content-Type-Options": "nosniff",
			"Referrer-Policy": "no-referrer",
		},
	});
}
export function post(path: string, data: unknown, signal: AbortSignal) {
	return new Request("https://internal.invalid/" + path, {
		method: "POST",
		body: JSON.stringify(data),
		headers: { "Content-Type": "application/json" },
		signal,
	});
}
export function call(binding: Fetcher, path: string, data: unknown) {
	return Effect.gen(function* () {
		const reply = yield* remote((signal) => binding.fetch(post(path, data, signal)));
		if (!reply.ok)
			return yield* reply.status === 403 ? denied() : reply.status === 409 ? stale() : unknown();
		return yield* bytes(reply, 8192).pipe(Effect.flatMap(parse));
	});
}
export async function serve(program: Effect.Effect<Response, Reject, Platform>, signal?: AbortSignal) {
	const result = await Effect.runPromiseExit(
		program.pipe(Effect.timeout(10000), Effect.provide(Layer.merge(Live, Logger.layer([])))),
		{ signal },
	);
	if (Exit.isSuccess(result)) return result.value;
	const c = result.cause;
	const e = Cause.squash(c);
	if (!Cause.hasDies(c) && !Cause.hasInterrupts(c) && e instanceof Reject)
		return json({ error: e.code, v: 1, retryAfter: e.retryAfter }, e.status);
	return json({ error: "unknown", v: 1 }, 503);
}
export function atomic<T>(storage: DurableObjectStorage, fn: (sql: SqlStorage) => T) {
	return Effect.gen(function* () {
		const output = yield* attempt(() => storage.transactionSync(() => fn(storage.sql)));
		yield* remote(() => storage.sync());
		return output;
	});
}
export const one = (q: SqlStorage, sql: string, ...values: SqlStorageValue[]) =>
	q.exec(sql, ...values).toArray()[0];
export const day = (t: number) => Math.floor(t / 86400);
