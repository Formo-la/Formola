import { bindings, defineConfig, exports, triggers } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };
export default defineConfig(({ mode }) => {
	if (mode !== "development" && mode !== "staging")
		throw new Error("Explicit staging or development mode required");
	const name = "formola-accounts-" + mode;
	return {
		worker: {
			name,
			entrypoint,
			compatibilityDate: "2026-12-16",
			observability: { enabled: false },
			logpush: false,
			exports: { Directory: exports.durableObject({ storage: "sqlite" }) },
			triggers: [triggers.scheduled({ schedule: "17 * * * *" })],
			env: {
				DB: bindings.durableObject({ worker: name, exportName: "Directory" }),
				ADMISSION: bindings.text("closed"),
				PILOT_SLOTS: bindings.text("19"),
				CLIENT_ID: bindings.secret(),
				CLIENT_SECRET: bindings.secret(),
				CALLBACK: bindings.secret(),
				APP_ORIGIN: bindings.secret(),
				ACL: bindings.worker({ worker: "formola-relay-" + mode, exportName: "Acl" }),
				COPIES: bindings.worker({ worker: "formola-publication-" + mode, exportName: "Inventory" }),
			},
		},
	};
});
