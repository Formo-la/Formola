#!/usr/bin/env bash
# Build an unsigned Formola development app bundle on macOS, and the server to try its
# sync with.
#
#   bash tools/mac-development.sh VERSION COMMIT [ACCOUNTS_ORIGIN RELAY_ORIGIN]
# Supply both public HTTPS origins only for a reviewed development service.
# The ordinary build has neither. Never pass credentials or read endpoints from a link.
#
# The result is a development artifact, not a release: ad-hoc signed, not notarized,
# compiled with FORMOLA_DEVELOPMENT, named "Formola Development" and storing data in its
# own folder. Production signing, custody and release qualification are unchanged.
set -euo pipefail

version=${1:?version, for example 0.1.0-dev.12}
commit=${2:?commit}
if [[ $# == 4 ]]; then
    # A narrow packaging policy for public DNS names. Never rewrite an input.
    # The worker still validates and pins both origins before use.
    python3 - "$3" "$4" <<'PY'
import re
import sys

label = r"(?!xn--)[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"
for origin in sys.argv[1:]:
    if (len(origin) > 200 or origin.endswith((".localhost", ".local"))
            or not re.fullmatch(rf"https://(?:{label}\.)+[a-z]{{2,63}}", origin)):
        sys.exit("Use a lowercase HTTPS domain without a port, path or credentials.")
if sys.argv[1] == sys.argv[2]:
    sys.exit("Use distinct account and relay origins.")
PY
elif [[ $# != 2 ]]; then
    echo "Supply both the account and relay origins, or neither." >&2
    exit 1
fi
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/.local/development"
app="$out/Formola Development.app"
flags=(-c release --package-path "$root/apps/mac" --product Formola -Xswiftc -enable-testing -Xswiftc -DFORMOLA_DEVELOPMENT)

cd "$root"
cargo build --locked --release -p formola-cli -p formola-sync --bin formola --bin formola-sync
# Apart from the helpers, so what the server needs doesn't change what they are made of.
cargo build --locked --release -p formola-self-host
python3 tools/fonts.py
swift build "${flags[@]}"
bin=$(swift build "${flags[@]}" --show-bin-path)

rm -rf "$out"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$app/Contents/Resources/Fonts"
# The development icon: rendered from apps/mac/Icon by tools/icon.py, packed by iconutil.
"${PYTHON:-python3}" tools/icon.py "$out/icon" --variant development
iconutil -c icns "$out/icon/development.iconset" -o "$app/Contents/Resources/AppIcon.icns"
cp "$bin/Formola" "$app/Contents/MacOS/Formola"
cp target/release/formola target/release/formola-sync "$app/Contents/Helpers/"
cp apps/mac/Sources/FormolaInterface/Fonts/*.ttf apps/mac/Sources/FormolaInterface/Fonts/OFL-*.txt \
   "$app/Contents/Resources/Fonts/"
# Sign the helpers first: signing rewrites a binary, and the app records the final bytes.
codesign --force --sign - "$app/Contents/Helpers/formola" "$app/Contents/Helpers/formola-sync"
helper_sha=$(shasum -a 256 "$app/Contents/Helpers/formola" | cut -d' ' -f1)
sync_sha=$(shasum -a 256 "$app/Contents/Helpers/formola-sync" | cut -d' ' -f1)

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>la.formo.formola.development</string>
  <key>CFBundleName</key><string>Formola Development</string>
  <key>CFBundleDisplayName</key><string>Formola Development</string>
  <key>CFBundleExecutable</key><string>Formola</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleURLTypes</key>
  <array><dict>
    <key>CFBundleURLName</key><string>la.formo.invitation</string>
    <key>CFBundleTypeRole</key><string>Viewer</string>
    <key>CFBundleURLSchemes</key><array><string>formola</string></array>
  </dict></array>
  <key>CFBundleVersion</key><string>${version##*.}</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>NSCameraUsageDescription</key><string>Formola reads an invitation's code from another screen. It keeps no pictures.</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>FormolaBuildChannel</key><string>development</string>
  <key>FormolaCommit</key><string>${commit}</string>
  <key>FormolaHelperSHA256</key><string>${helper_sha}</string>
  <key>FormolaSyncSHA256</key><string>${sync_sha}</string>
</dict>
</plist>
PLIST
if [[ $# == 4 ]]; then
    plutil -insert FormolaAccountsOrigin -string "$3" "$app/Contents/Info.plist"
    plutil -insert FormolaRelayOrigin -string "$4" "$app/Contents/Info.plist"
fi
plutil -lint "$app/Contents/Info.plist"

cat > "$out/DEVELOPMENT.txt" <<TEXT
Formola Development ${version} (${commit})

This is an unsigned development build, not a release. It is ad-hoc signed and not
notarized, so macOS asks before opening it the first time. It keeps its data in
~/Library/Application Support/Formola Development, separate from any release.
Fonts are under the SIL Open Font License 1.1; see Contents/Resources/Fonts.

Sync is a preview for test workspaces. Nobody independent has reviewed its encryption
yet. It works with a server you run yourself. Its keys are one item in your login
keychain. Every new build asks once before reading it.
TEXT
if [[ $# == 4 ]]; then
    cat >> "$out/DEVELOPMENT.txt" <<TEXT

For hosted tests, this build uses $3 for accounts and $4 for encrypted
workspace copies. Check both addresses before signing in. The server setup
below applies only to self-hosting.
TEXT
fi
cat >> "$out/DEVELOPMENT.txt" <<TEXT

To try it on one Mac, unzip both files and open Terminal in their folder.

1. Start the server. macOS blocks a downloaded tool until the first line allows it. The
   server says nothing and runs until you press Control-C.

     xattr -d com.apple.quarantine formola-self-host
     ./formola-self-host serve formola-test.db 127.0.0.1:9090

2. In Formola, turn on sync in Settings, Account, and choose your own server at
   http://127.0.0.1:9090. Formola shows the command that makes the code it asks for.
   Run it in a second Terminal window in the same folder, as ./formola-self-host, with
   formola-test.db for DATABASE.

3. Open a second copy with a folder of its own. It stands for another Mac. If you moved
   the app, name its new place.

     open -n --env FORMOLA_DEVELOPMENT_HOME="\$HOME/Formola second Mac" "Formola Development.app"

4. In the first copy, choose Sync, Add a device, then Create invitation link.
   Share the private link with the second Mac. When testing two copies on one
   Mac, choose Copy invitation link and paste it in Join a Workspace in the
   second copy so macOS doesn't open the wrong copy. Check the server address
   and choose Accept invitation. You can quit either copy between steps.

5. Return to Sync on the first Mac. Choose Check for acceptance if needed,
   then Review device. Grant access only if you recognize the new device.
   In the second copy, return to Join a Workspace, choose Check access and
   confirm the workspace and name before joining. Reopen the workspace and
   check the same issue on both Macs.

To invite another person, choose Add a person instead. Send the link only to
the intended recipient. Their device name is self-reported. For an independent
check with both devices present, choose Other ways to pair, then Pair live
instead. Remove any device granted access by mistake.

Delete formola-test.db and the second copy's folder when you are done. A real second Mac
reaches the same address through a tunnel, ssh -L 9090:127.0.0.1:9090 THIS-MAC.
TEXT

# Ad-hoc signatures only. They let macOS run the arm64 code; they are not an identity.
codesign --force --sign - "$app"
codesign --verify --strict --verbose=1 "$app"

zip="Formola-Development-${version}-macos-arm64.zip"
server="formola-self-host-${version}-macos-arm64.zip"
cp target/release/formola-self-host "$out/"
codesign --force --sign - "$out/formola-self-host"
(cd "$out" && ditto -c -k --keepParent "Formola Development.app" "$zip" && ditto -c -k formola-self-host "$server" \
  && shasum -a 256 "$zip" "$server" > SHA256SUMS)
echo "$out/$zip"
