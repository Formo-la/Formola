// The measured reservation ceiling leaves headroom below the planning envelope.
// An older binding has no override. Invalid explicit values close admission.
export function pilotSlots(mode: string, limit?: string): number {
	if (mode !== "open") return 0;
	if (limit === undefined) return 19;
	return /^(?:[0-9]|1[0-9])$/.test(limit) ? Number(limit) : 0;
}
