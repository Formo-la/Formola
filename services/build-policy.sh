#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/self-host"
test "$(wasm-bindgen --version)" = "wasm-bindgen 0.2.130"
cargo build --locked --lib --no-default-features --release --target wasm32-unknown-unknown
out="$(cargo metadata --locked --no-deps --format-version 1 | node -pe 'JSON.parse(require("node:fs").readFileSync(0)).target_directory')"
wasm-bindgen --target web --out-name relay --out-dir "$here/relay/src/generated" "$out/wasm32-unknown-unknown/release/formola_self_host.wasm"
