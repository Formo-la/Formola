import { expect, it } from "vitest";
import { pilotSlots } from "./src/admission";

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
