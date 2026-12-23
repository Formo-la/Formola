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
probe=$(realpath "$(dirname "$0")/probes/opencode.py")
case "${3-}" in
  "") runner=$probe ;;
  --lease) runner=$(realpath "$(dirname "$0")/probes/opencode_private.py") ;;
  *) exit 2 ;;
esac
status=0
for kind in control bridge; do
  server=$bridge
  if [ "$kind" = control ]; then server=$probe; fi
  mkdir -p "$scratch/$kind"/{work,home}
  sed 's|/absolute/verified/formola|/tools/formola|' "$profile" > "$scratch/$kind/work/opencode.json"
  timeout --kill-after=3s 300s bwrap --unshare-all --die-with-parent --new-session \
    --clearenv --setenv HOME /home/test --setenv PATH /tools:/usr/bin \
    --setenv LANG C.UTF-8 --setenv NO_COLOR 1 \
    --ro-bind /usr /usr --ro-bind /lib /lib --ro-bind /lib64 /lib64 \
    --ro-bind /bin /bin --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run \
    --bind "$scratch/$kind/work" /work --bind "$scratch/$kind/home" /home/test \
    --ro-bind "$opencode" /tools/opencode --ro-bind "$server" /tools/formola \
    --ro-bind "$runner" /tools/probe.py --chdir /work /bin/sh -ec '
      git init -q
      opencode --version
      exec python3 /tools/probe.py "$1"
    ' sh "$kind" || {
      result=$?
      if [ "$result" != 42 ]; then exit "$result"; fi
      status=42
    }
done
exit "$status"
