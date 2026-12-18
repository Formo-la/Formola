import { defineConfig } from "vitest/config";
export default defineConfig({ resolve: { dedupe: ["effect"] }, test: { maxWorkers: 1 } });
