import * as S from "effect/Schema";
import { id, slot } from "./boundary";
export const identity = S.Struct({
	handle: id,
	deadline: S.Finite,
	alias: slot,
	digest: S.String,
	initialize: S.Boolean,
	recovery: S.Boolean,
	admitted: S.Array(S.String),
	session: id,
	account: slot,
});
export const member = S.Struct({ slot, alias: slot, digest: id });
export const acl = S.Struct({
	owner: slot,
	gen: S.Finite,
	retired: S.Boolean,
	roster: S.Array(member),
	pending: S.NullOr(S.Struct({ added: S.Array(slot), start: S.Finite })),
});
export const action = S.Literals(["create", "update", "withdraw", "badge"]);
export const base = { handle: id, ref: id, op: slot, action, edition: S.Finite, projection: id };
export const claim = S.Struct({ ...base, permit: id });
export const permit = S.Struct({ ...base, slot, policy: slot });
export const authorization = S.Struct({
	account: slot,
	device: slot,
	owner: S.Boolean,
	expires: S.Finite,
	issued: S.Finite,
});
export const emergency = S.Struct({ ref: id, handle: id, account: slot, owner: S.Boolean });
