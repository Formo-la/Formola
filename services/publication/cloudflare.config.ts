import { bindings, defineConfig, exports, triggers } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };
export default defineConfig(({ mode }) => {
	if (mode !== "development" && mode !== "staging")
		throw new Error("Explicit staging or development mode required");
	const name = "formola-publication-" + mode;
	return {
		worker: {
			name,
			entrypoint,
			compatibilityDate: "2026-12-16",
			workersDev: false,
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
			exports: { Publications: exports.durableObject({ storage: "sqlite" }) },
			triggers: [triggers.scheduled({ schedule: "17 * * * *" })],
			env: {
				TRIAL: bindings.text("formola-private-v1"),
				DB: bindings.durableObject({ worker: name, exportName: "Publications" }),
				PUBLIC_ORIGIN: bindings.text("https://public.invalid"),
				MANAGE_ORIGIN: bindings.text("https://publish.invalid"),
				ENABLE: bindings.text("closed"),
				OPERATOR_DIGEST: bindings.secret(),
				CONSENT: bindings.worker({ worker: "formola-relay-" + mode, exportName: "Consume" }),
			},
		},
	};
});
