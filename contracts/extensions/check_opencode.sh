#!/bin/bash
# Requires a disposable Linux x86-64 user namespace. No service or model access.
set -eu
bridge=$(realpath "$1")
opencode=$(realpath "$2")
profile=$(dirname "$0")/opencode.json
digest=ad17f7241abb4b8d564e5fd8e494568262d9dc4690054047b572019dae4f302d
test "$(sha256sum "$opencode" | cut -d' ' -f1)" = "$digest"
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
mkdir -p "$scratch"/{work,home}
sed 's|/absolute/verified/formola|/tools/formola|' "$profile" > "$scratch/work/opencode.json"
timeout --kill-after=3s 300s bwrap --unshare-all --die-with-parent --new-session \
  --clearenv --setenv HOME /home/test --setenv PATH /tools:/usr/bin \
  --setenv LANG C.UTF-8 --setenv NO_COLOR 1 \
  --ro-bind /usr /usr --ro-bind /lib /lib --ro-bind /lib64 /lib64 \
  --ro-bind /bin /bin --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run \
  --bind "$scratch/work" /work --bind "$scratch/home" /home/test \
  --ro-bind "$opencode" /tools/opencode --ro-bind "$bridge" /tools/formola \
  --chdir /work /bin/sh -ec '
    git init -q
    opencode --version
    opencode mcp list --standalone
    opencode mcp list
    sleep 20
    opencode mcp list
  '
