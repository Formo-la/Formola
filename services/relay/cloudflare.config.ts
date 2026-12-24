import { bindings, defineConfig, exports } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };
export default defineConfig(({ mode }) => {
	const bootstrap = mode === "staging-bootstrap";
	if (!bootstrap && mode !== "development" && mode !== "staging")
		throw new Error("Explicit staging or development mode required");
	const name = "formola-relay-" + (bootstrap ? "staging" : mode);
	return {
		worker: {
			name,
			entrypoint,
			compatibilityDate: "2026-12-16",
			workersDev: mode === "staging",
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
			exports: { Workspace: exports.durableObject({ storage: "sqlite" }) },

			env: {
				TRIAL: bindings.text("formola-private-v1"),
				DB: bindings.durableObject({ worker: name, exportName: "Workspace" }),
				...(bootstrap
					? {}
					: { ACCOUNTS: bindings.worker({ worker: "formola-accounts-" + mode, exportName: "Gate" }) }),
			},
		},
	};
});
