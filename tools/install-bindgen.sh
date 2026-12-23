#!/usr/bin/env bash
set -euo pipefail
version=0.2.130
pkg="wasm-bindgen-$version-x86_64-unknown-linux-musl"
mkdir -p "$RUNNER_TEMP/wasm"
cd "$RUNNER_TEMP/wasm"
curl -fSL --retry 3 "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$pkg.tar.gz" -o tool.tar.gz
echo '9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f  tool.tar.gz' | sha256sum -c
tar xzf tool.tar.gz "$pkg/wasm-bindgen"
echo "$PWD/$pkg" >> "$GITHUB_PATH"
