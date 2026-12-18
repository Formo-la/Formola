
"""Linux-only directional TS timing on a disposable, already-bound consumer."""

import json
from pathlib import Path
import shutil
import sys
import tempfile


ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "node_modules" / ".bin"
sys.path.insert(0, str(ROOT.parents[1] / "tools"))
sys.dont_write_bytecode = True
from lane import run


def record(path, label, *args):
    print(label, flush=True)
    run(*args, cwd=str(path))


def bundle(path, label):
    record(path, label, BIN / "esbuild", "src/client.ts", "src/worker.ts",
           "--bundle", "--platform=browser", "--format=esm", "--minify",
           "--target=es2022", "--outdir=out", "--log-level=error")


def replace(target, before, after, expected=1):
    content = target.read_text()
    if content.count(before) != expected:
        raise SystemExit("Update the measurement fixture to match the implementation.")
    target.write_text(content.replace(before, after))


lock = json.loads((ROOT / "package-lock.json").read_text())["packages"]
print(json.dumps({"locked_npm_entries": len(lock) - 1}), flush=True)
with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    (work / "node_modules").symlink_to(ROOT / "node_modules", target_is_directory=True)
    shutil.copyfile(ROOT / "tsconfig.json", work / "tsconfig.json")
    for part in ("src", "test"):
        shutil.copytree(ROOT / part, work / part)
    (work / "gen").mkdir()
    for name in ("version.ts", "formola_web.js", "formola_web.d.ts"):
        shutil.copyfile(ROOT / "gen" / name, work / "gen" / name)
    check = [BIN / "tsc", "-p", "tsconfig.json", "--noEmit"]
    record(work, "strict", *check)
    record(work, "strict-repeat", *check)
    record(work, "effect", BIN / "effect-tsgo", "tsc@7.0.2", *check[1:])
    bundle(work, "fresh-output")
    bundle(work, "identical")
    client = work / "src" / "client.ts"
    replace(client, "performance.now() + 5000", "performance.now() + 5001")
    bundle(work, "private-edit")
    shutil.copyfile(ROOT / "src" / "client.ts", client)
    replace(client, "export function openClient(", "export function openClientProbe(")
    consumer = work / "test" / "browser.test.ts"
    replace(consumer, "window.adapter.openClient(", "window.adapter.openClientProbe(", expected=3)
    record(work, "public-edit-strict", *check)
    bundle(work, "public-edit")
