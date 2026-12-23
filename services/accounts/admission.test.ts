import { expect, it } from "vitest";
import { pilotSlots, testers } from "./src/admission";

it("operators can reduce the reservation ceiling without overriding the gate", () => {
	expect(pilotSlots("open")).toBe(19);
	for (let slots = 0; slots <= 19; slots++) {
		expect(pilotSlots("open", String(slots))).toBe(slots);
		expect(pilotSlots("closed", String(slots))).toBe(0);
	}
	for (const invalid of ["", "00", " 2", "9\n", "+1", "-1", "1.5", "20", "1e1", "Infinity"]) {
		expect(pilotSlots("open", invalid)).toBe(0);
	}
});

const trial = {
	CLIENT_ID: "example-client",
	APP_ORIGIN: "https://app.invalid",
	CALLBACK: "https://accounts.invalid/v1/callback",
	LOGIN_MODE: "private-device",
	TESTER_IDS: "12,125",
};

it("requires an exact list of at most eight distinct numeric GitHub identities", () => {
	const policy = testers(trial);
	expect(policy?.web).toBe(false);
	for (const id of ["12", "125"]) expect(policy?.allows(id)).toBe(true);
	for (const id of ["1", "012", "1250", 12, null, undefined]) expect(policy?.allows(id)).toBe(false);
	for (const ids of [
		"",
		"*",
		"0",
		"12,*",
		"12\n",
		"12, 2",
		"12,12",
		"012",
		"-12",
		"1e2",
		"12,",
		"12.0",
		"1,2,3,4,5,6,7,8,9",
		"9007199254740992",
		"1".repeat(136),
	])
		expect(testers({ ...trial, TESTER_IDS: ids })).toBeUndefined();
	const eight = { ...trial, TESTER_IDS: "1,2,3,4,5,6,7,9007199254740991" };
	expect(testers(eight)?.allows("9007199254740991")).toBe(true);
	expect(testers({ ...trial, LOGIN_MODE: "" })).toBeUndefined();
});

it("cannot activate synthetic browser login for another OAuth client or service", () => {
	const fixture = { ...trial, LOGIN_MODE: "fixture", CLIENT_ID: "synthetic", TESTER_IDS: "" };
	expect(testers(fixture)?.web).toBe(true);
	expect(testers({ ...fixture, CLIENT_ID: trial.CLIENT_ID })).toBeUndefined();
	expect(testers({ ...fixture, APP_ORIGIN: "https://other.invalid" })).toBeUndefined();
	expect(testers({ ...fixture, CALLBACK: "https://other.invalid/v1/callback" })).toBeUndefined();
});
