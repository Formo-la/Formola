
"""Bind the public cache to exactly one browser runtime and optional document."""

import argparse
import base64
import gzip
import hashlib
import json
from pathlib import Path
import shutil


def digest(data):
    return hashlib.sha256(data).digest()


parser = argparse.ArgumentParser()
parser.add_argument("--document", type=Path, help="Public HTML served at the relative route open")
parser.add_argument("--out", type=Path, default=Path("dist"))
args = parser.parse_args()
out = args.out
out.mkdir(exist_ok=True)
gen = Path("gen")
shutil.copyfile(gen / "worker.js", out / "worker.js")
for name in ("client.js", "formola_web_bg.wasm", "NOTICE.txt"):
    shutil.copyfile(gen / name, out / name)

assets = ["client.js", "formola_web_bg.wasm", "NOTICE.txt"]
if args.document:
    shutil.copyfile(args.document, out / "open")
    assets.append("open")
elif (out / "open").exists():
    raise SystemExit("Refusing to leave a stale shell. Package to a fresh directory.")

manifest = [
    {
        "url": name,
        "integrity": "sha256-" + base64.b64encode(digest((out / name).read_bytes())).decode(),
    }
    for name in assets
]
worker = (out / "worker.js").read_bytes()
encoded = json.dumps(manifest, separators=(",", ":"))
generation = digest(encoded.encode() + worker).hex()
preamble = f'const cacheName="{generation}",assets={encoded};\n'
(out / "worker.js").write_bytes(preamble.encode() + worker)
sizes = {}
for name in sorted([*assets, "worker.js"]):
    content = (out / name).read_bytes()
    print(name, len(content), "raw", len(gzip.compress(content, mtime=0)), "gzip")

    sizes[name] = {"bytes": len(content), "gzip": len(gzip.compress(content, mtime=0)),
                   "sha256": digest(content).hex()}
report = json.dumps({"generation": generation, "assets": sizes}, indent=2, sort_keys=True).encode()+b"\n"
evidence = Path(__file__).resolve().parents[3]/".local/evidence"
evidence.mkdir(exist_ok=True, parents=True)
(evidence / (digest(report).hex()+".json")).write_bytes(report)
