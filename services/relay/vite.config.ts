import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";
export default defineConfig({ resolve: { dedupe: ["effect"] }, plugins: [cloudflare()] });
