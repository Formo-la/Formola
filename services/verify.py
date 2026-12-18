"""Fail on a mistargeted Worker build or ineffective project-local TS diagnostics."""
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

base = Path(__file__).resolve().parent
projects = {
    "accounts": ("Directory", ["ACL", "COPIES"]),
    "relay": ("Workspace", ["ACCOUNTS"]),
    "publication": ("Publications", ["CONSENT"]),
}


def reject(folder, command, reason):
    exe = folder / "node_modules" / ".bin" / command[0]
    result = subprocess.run(
        [exe, *command[1:]], cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
    )
    if result.returncode != 1 or reason not in result.stdout:
        raise RuntimeError("ineffective " + reason)


def audit(project):
    folder = base / project
    cls, services = projects[project]
    build = folder / ".cloudflare/output/v1"
    worker = build / "workers/default"
    context = json.loads((build / "config.json").read_text())
    assert context["buildContext"]["mode"] == "staging"
    assert context["producer"]["version"] == "2.2.0"
    cfg = json.loads((worker / "worker.config.json").read_text())
    assert cfg["name"] == f"formola-{project}-staging"
    assert cfg["observability"]["enabled"] is False and cfg["logpush"] is False
    assert cfg["compatibilityDate"] == "2026-12-16"
    assert cfg["exports"][cls] == {"type": "durable-object", "storage": "sqlite"}
    env = cfg["env"]
    assert env["DB"]["worker"] == cfg["name"] and env["DB"]["exportName"] == cls
    assert sorted(key for key, v in env.items() if v["type"] == "worker") == sorted(services)
    assert all(env[name]["worker"].endswith("-staging") for name in services)
    assert all(v == {"type": "secret"} for v in env.values() if v["type"] == "secret")
    if project != "relay":
        assert env["ADMISSION" if project == "accounts" else "ENABLE"]["value"] == "closed"
    generated = (folder / ".cloudflare/types/index.d.ts").read_text()
    assert "InferEnv<__WorkerConfig>" in generated and "InferDurableNamespaces<__WorkerConfig>" in generated
    digest = hashlib.sha256()
    for file in sorted(build.rglob("*")):
        if file.is_file():
            raw = file.read_bytes()
            assert b"only-synthetic" not in raw and b"PRIVATE KEY-----" not in raw
            digest.update(file.relative_to(build).as_posix().encode() + b"\0" + hashlib.sha256(raw).digest())
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        test = Path(tmp)
        js = test / "failure.ts"
        cfg = test / "tsconfig.json"
        cfg.write_text(json.dumps({"extends": "../tsconfig.json", "include": ["failure.ts"]}))
        js.write_text('import "node:fs";\n')
        reject(folder, ["biome", "lint", str(js)], "noRestrictedImports")
        js.write_text('import * as Effect from "effect/Effect";\nEffect.succeed(1);\n')
        reject(folder, ["effect-tsgo", "tsc@7.0.2", "-p", str(cfg), "--noEmit"], "floatingEffect")
    print(project, digest.hexdigest(), "verified", flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions disabled")
    for package in projects:
        audit(package)
