import { bindings, defineConfig, exports } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };
export default defineConfig(({ mode }) => {
	if (mode !== "development" && mode !== "staging")
		throw new Error("Explicit staging or development mode required");
	const name = "formola-relay-" + mode;
	return {
		worker: {
			name,
			entrypoint,
			compatibilityDate: "2026-12-16",
			observability: { enabled: false },
			logpush: false,
			exports: { Workspace: exports.durableObject({ storage: "sqlite" }) },

			env: {
				DB: bindings.durableObject({ worker: name, exportName: "Workspace" }),
				ACCOUNTS: bindings.worker({ worker: "formola-accounts-" + mode, exportName: "Gate" }),
			},
		},
	};
});
