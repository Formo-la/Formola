#!/usr/bin/env bash
set -euo pipefail
audit="$(mktemp -d)"
package=cargo-deny-0.22.3-x86_64-unknown-linux-musl
curl -fLsS --retry 3 "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/$package.tar.gz" -o "$audit/tool.tar.gz"
echo "f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c  $audit/tool.tar.gz" | sha256sum -c
tar xzf "$audit/tool.tar.gz" -C "$audit" "$package/cargo-deny"
export PATH="$audit/$package:$PATH"
cargo deny --version
cargo deny --locked check
