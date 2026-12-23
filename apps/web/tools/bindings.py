"""Build the matching, locked WASM ABI and generate the browser glue."""

import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "apps" / "web" / "gen"
VERSION = "0.2.130"

if subprocess.check_output(["wasm-bindgen", "-V"], text=True).strip() != f"wasm-bindgen {VERSION}":
    raise SystemExit(f"Expected wasm-bindgen {VERSION}")

command = [
    "cargo", "build", "--locked", "--release", "--target", "wasm32-unknown-unknown",
    "--manifest-path", str(ROOT / "crates" / "formola-web" / "Cargo.toml"),
    "--message-format=json-render-diagnostics",
    # Only this browser build uses size-oriented whole-program codegen.
    # Keep validation and the private recovery ABI in the budgeted module.
    "--config", 'profile.release.lto="fat"',
    "--config", 'profile.release.opt-level="z"',
    "--config", "profile.release.codegen-units=1",
]
# Panic locations in releases otherwise contain machine-specific absolute
# paths. Preserve any caller-supplied encoded or ordinary compiler flags.
env = os.environ.copy()
cargo_home = Path(env.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
flags = env.get("CARGO_ENCODED_RUSTFLAGS", "\x1f".join(env.get(
    "RUSTFLAGS", env.get("CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS", "")
).split()))
extra = [f"--remap-path-prefix={ROOT}=/formola", f"--remap-path-prefix={cargo_home}=/cargo"]
env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(filter(None, [flags, *extra]))
process = subprocess.run(command, env=env, check=True, text=True, stdout=subprocess.PIPE)
wasm, = [
    Path(filename)
    for message in map(json.loads, process.stdout.splitlines())
    if message.get("target", {}).get("name") == "formola_web"
    for filename in message.get("filenames", [])
    if filename.endswith(".wasm")
]
subprocess.run(
    ["wasm-bindgen", "--target", "web", "--remove-name-section",
     "--remove-producers-section", "--out-dir", str(OUT), str(wasm)], check=True
)
schema = ROOT / "contracts" / "local" / "v2" / "schema.json"
digest = hashlib.sha256(schema.read_bytes()).hexdigest()
views_digest = hashlib.sha256((schema.parent / "views.json").read_bytes()).hexdigest()
manifest = json.loads((schema.parent / "manifest.json").read_text())
if manifest[schema.name] != digest or manifest["views.json"] != views_digest:
    raise SystemExit("Unapproved protocol digest")
(OUT / "version.ts").write_text(
    f"export const schemaDigest = {json.dumps(digest)} as const\n"
    f"export const viewsDigest = {json.dumps(views_digest)} as const\n"
)
codes = json.loads(schema.read_text())["$defs"]["error"]["properties"]["code"]["enum"]
wasm_hash = hashlib.sha256((OUT / "formola_web_bg.wasm").read_bytes()).digest()
integrity = "sha256-" + base64.b64encode(wasm_hash).decode()
with (OUT / "version.ts").open("a") as stream:
    stream.write(f"export const faultCodes: ReadonlySet<string> = new Set({json.dumps(codes)})\n")
    stream.write(f"export const integrity = {json.dumps(integrity)} as const\n")

# Cover dependencies compiled for this specific invocation, including proc
# macros. Do not pull other workspace dependency trees into browser notices.
notices = {}
for message in map(json.loads, process.stdout.splitlines()):
    if message.get("reason") != "compiler-artifact":
        continue
    source, _, name = message["package_id"].partition("#")
    if source.startswith("path+file:"):
        continue
    if not source.startswith("registry+"):
        raise SystemExit("Unreviewed browser dependency source")
    root = Path(message["manifest_path"]).parent
    files = [root / "LICENSE-MIT"]
    if name.startswith("unicode-ident@"):
        files.append(root / "LICENSE-UNICODE")
    notices[name] = "\n".join(file.read_text() for file in files)

effect = OUT.parent / "node_modules" / "effect"
notices["effect@" + json.loads((effect / "package.json").read_text())["version"]] = (
    (effect / "LICENSE").read_text() + "\n" + (effect / "THIRD_PARTY_NOTICES.md").read_text()
)
(OUT / "NOTICE.txt").write_text(
    "\n\n".join(f"{name}\n{text.strip()}" for name, text in sorted(notices.items())) + "\n"
)
