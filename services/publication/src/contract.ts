import * as Effect from "effect/Effect";
import * as S from "effect/Schema";
import { decode, empty, hex, id, invalid, parse, remote } from "../../boundary";
import { base } from "../../host-schema";

export const publish = S.Struct({ ...base, permit: id, copy: S.String });
const text = S.String.check(
	S.makeFilter(
		(s) =>
			s.isWellFormed() &&
			Array.from(s).every(
				(c) => c === "\n" || c === "\r" || c === "\t" || (c >= " " && c.charCodeAt(0) !== 127),
			),
	),
);
const line = text.check(S.isPattern(/^[^\r\n]{1,1024}$/u));
const plan = S.Struct({ title: line, status: line });
const fields = S.Struct({
	title: line,
	displayKey: S.optional(line),
	status: S.optional(line),
	priority: S.optional(line),
	description: S.optional(text),
	labels: S.optional(S.Array(line)),
	due: S.optional(line),
	plan: S.optional(S.Array(plan)),
});
const ttl = S.NullOr(S.Literals([1, 7, 30]));
const document = S.Struct({ fields, ttl: S.optional(ttl) });
const badge = S.Struct({ count: S.Finite, observed: S.Finite, seq: S.Finite });
function projection(action: typeof publish.Type.action, value: unknown, now: number) {
	return Effect.gen(function* () {
		if (action === "withdraw") {
			yield* decode(empty, value);
			return { canonical: "{}", payload: "", ttl: null, seq: null };
		}
		if (action === "badge") {
			const b = yield* decode(badge, value);
			if (
				![b.count, b.observed, b.seq].every((i) => Number.isSafeInteger(i) && i >= 0) ||
				b.observed > now
			)
				return yield* invalid();
			return {
				canonical: JSON.stringify(b),
				payload: JSON.stringify({ count: b.count, observed: b.observed }),
				ttl: null,
				seq: b.seq,
			};
		}
		const d = yield* decode(document, value);
		if (!d.fields.title.trim()) return yield* invalid();
		return { canonical: JSON.stringify(d), payload: JSON.stringify(d.fields), ttl: d.ttl, seq: null };
	});
}
export function verify(input: typeof publish.Type, now: number) {
	return Effect.gen(function* () {
		const bytes = new TextEncoder().encode(input.copy);
		if (bytes.length > 65536 || !Number.isSafeInteger(input.edition) || input.edition < 0)
			return yield* invalid();
		const hash = hex(new Uint8Array(yield* remote(() => crypto.subtle.digest("SHA-256", bytes))));
		if (hash !== input.projection) return yield* invalid();
		const result = yield* projection(input.action, yield* parse(bytes), now);
		if (input.copy !== result.canonical) return yield* invalid();
		return result;
	});
}
