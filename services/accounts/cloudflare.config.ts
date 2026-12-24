import { bindings, defineConfig, exports, triggers } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };
export default defineConfig(({ mode }) => {
	const trial = mode === "staging-trial";
	if (!trial && mode !== "development" && mode !== "staging")
		throw new Error("Explicit staging or development mode required");
	const target = trial ? "staging" : mode;
	const name = "formola-accounts-" + target;
	return {
		worker: {
			name,
			entrypoint,
			compatibilityDate: "2026-12-16",
			workersDev: target === "staging",
			previewUrls: false,
			observability: {
				enabled: false,
				logs: { enabled: false, invocationLogs: false, persist: false },
				traces: { enabled: false },
				issues: { enabled: false },
				redactQueryString: true,
			},
			logpush: false,
			limits: { cpuMs: 100 },
			exports: { Directory: exports.durableObject({ storage: "sqlite" }) },
			triggers: [triggers.scheduled({ schedule: "17 * * * *" })],
			env: {
				TRIAL: bindings.text("formola-private-v1"),
				DB: bindings.durableObject({ worker: name, exportName: "Directory" }),
				ADMISSION: bindings.text(trial ? "open" : "closed"),
				PILOT_SLOTS: bindings.text(trial ? "4" : "19"),
				LOGIN_MODE: bindings.text("private-device"),
				TESTER_IDS: bindings.secret(),
				CLIENT_ID: bindings.secret(),
				CLIENT_SECRET: bindings.secret(),
				CALLBACK: bindings.secret(),
				APP_ORIGIN: bindings.secret(),
				ACL: bindings.worker({ worker: "formola-relay-" + target, exportName: "Acl" }),
				COPIES: bindings.worker({ worker: "formola-publication-" + target, exportName: "Inventory" }),
			},
		},
	};
});
