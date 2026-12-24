// The measured reservation ceiling leaves headroom below the planning envelope.
// An older binding has no override. Invalid explicit values close admission.
export function pilotSlots(mode: string, limit?: string): number {
	if (mode !== "open") return 0;
	if (limit === undefined) return 19;
	return /^(?:[0-9]|1[0-9])$/.test(limit) ? Number(limit) : 0;
}

export interface LoginSettings {
	CLIENT_ID: string;
	CALLBACK: string;
	APP_ORIGIN: string;
	LOGIN_MODE: string;
	TESTER_IDS: string;
}

/** Only the isolated provider fixture supports the browser and many synthetic
 * identities. A real OAuth registration cannot select this path. */
export function testers(env: LoginSettings) {
	if (
		env.LOGIN_MODE === "fixture" &&
		env.CLIENT_ID === "synthetic" &&
		env.APP_ORIGIN === "https://app.invalid" &&
		env.CALLBACK === "https://accounts.invalid/v1/callback"
	)
		return {
			web: true,
			allows: (id: unknown) => typeof id === "string" && /^[1-9][0-9]{0,3}$/.test(id),
		};
	const value = env.TESTER_IDS;
	if (env.LOGIN_MODE !== "private-device" || typeof value !== "string" || value.length > 135) return;
	const ids = value.split(",");
	if (
		ids.length > 8 ||
		new Set(ids).size !== ids.length ||
		ids.some((id) => !/^[1-9][0-9]{0,15}$/.test(id) || !Number.isSafeInteger(Number(id)))
	)
		return;
	return { web: false, allows: (id: unknown) => typeof id === "string" && ids.includes(id) };
}

export type Testers = NonNullable<ReturnType<typeof testers>>;
