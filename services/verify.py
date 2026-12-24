"""Fail on a mistargeted Worker build or ineffective project-local TS diagnostics."""
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

base = Path(__file__).resolve().parent
projects = {
    "accounts": ("Directory", {"ACL": ("relay", "Acl"), "COPIES": ("publication", "Inventory")},
                 ("CLIENT_ID", "CLIENT_SECRET", "CALLBACK", "APP_ORIGIN", "TESTER_IDS"),
                 {"ADMISSION": "closed", "PILOT_SLOTS": "19", "LOGIN_MODE": "private-device"}),
    "relay": ("Workspace", {"ACCOUNTS": ("accounts", "Gate")}, (), {}),
    "publication": ("Publications", {"CONSENT": ("relay", "Consume")}, ("OPERATOR_DIGEST",),
                    {"ENABLE": "closed", "PUBLIC_ORIGIN": "https://public.invalid",
                     "MANAGE_ORIGIN": "https://publish.invalid"}),
}


def validate_bindings(project, cfg, mode="staging"):
    cls, services, secrets, settings = projects[project]
    bootstrap = mode == "staging-bootstrap" and project == "relay"
    if mode == "staging-trial" and project == "accounts":
        settings = {**settings, "ADMISSION": "open", "PILOT_SLOTS": "4"}
    elif bootstrap:
        services = {}
    elif mode != "staging":
        raise RuntimeError("unexpected staging mode")
    name = f"formola-{project}-staging"
    expected = {
        "TRIAL": {"type": "text", "value": "formola-private-v1"},
        "DB": {"type": "durable-object", "worker": name, "exportName": cls},
        **{k: {"type": "worker", "worker": f"formola-{target}-staging", "exportName": entry}
           for k, (target, entry) in services.items()},
        **{k: {"type": "secret"} for k in secrets},
        **{k: {"type": "text", "value": value} for k, value in settings.items()},
    }
    scheduled = [] if project == "relay" else [{"type": "scheduled", "schedule": "17 * * * *"}]
    # Do not render an unexpected binding. It could contain literal credentials.
    if cfg["name"] != name or cfg["env"] != expected or cfg.get("triggers", []) != scheduled:
        raise RuntimeError("unexpected staging bindings or triggers")
    if cfg["exports"] != {cls: {"type": "durable-object", "storage": "sqlite"}}:
        raise RuntimeError("unexpected staging object")
    keys = {"name", "env", "exports", "manifest", "compatibilityDate", "observability",
            "logpush", "previewUrls", "workersDev", "triggers", "limits"}
    quiet = {"enabled": False, "redactQueryString": True, "issues": {"enabled": False},
             "logs": {"enabled": False, "invocationLogs": False, "persist": False},
             "traces": {"enabled": False}}
    # The account is on Workers Paid, where an unset limit means 30 seconds.
    if cfg.get("limits") != {"cpuMs": 100}:
        raise RuntimeError("unexpected CPU limit")
    if (set(cfg) - keys or cfg["observability"] != quiet or cfg["logpush"] is not False
            or cfg["compatibilityDate"] != "2026-12-16" or cfg["previewUrls"] is not False
            or cfg["workersDev"] is not (project != "publication" and not bootstrap)):
        raise RuntimeError("unexpected routing, logging or configuration")


def reject(folder, command, reason):
    exe = folder / "node_modules" / ".bin" / command[0]
    result = subprocess.run(
        [exe, *command[1:]], cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
    )
    if result.returncode != 1 or reason not in result.stdout:
        raise RuntimeError("ineffective " + reason)


def verify_output(project, build, mode="staging"):
    if not __debug__:
        raise RuntimeError("assertions disabled")
    worker = build / "workers/default"
    context = json.loads((build / "config.json").read_text())
    assert context["buildContext"] == {"mode": mode, "isPreview": False}
    assert context["producer"]["version"] == "2.2.0"
    cfg = json.loads((worker / "worker.config.json").read_text())
    validate_bindings(project, cfg, mode)
    digest = hashlib.sha256()
    for file in sorted(build.rglob("*")):
        if file.is_file():
            raw = file.read_bytes()
            assert b"only-synthetic" not in raw and b"PRIVATE KEY-----" not in raw
            digest.update(file.relative_to(build).as_posix().encode() + b"\0" + hashlib.sha256(raw).digest())
    return digest.hexdigest()


def audit(project):
    folder = base / project
    checksum = verify_output(project, folder / ".cloudflare/output/v1")
    generated = (folder / ".cloudflare/types/index.d.ts").read_text()
    assert "InferEnv<__WorkerConfig>" in generated and "InferDurableNamespaces<__WorkerConfig>" in generated
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        test = Path(tmp)
        js = test / "failure.ts"
        cfg = test / "tsconfig.json"
        cfg.write_text(json.dumps({"extends": "../tsconfig.json", "include": ["failure.ts"]}))
        js.write_text('import "node:fs";\n')
        reject(folder, ["biome", "lint", str(js)], "noRestrictedImports")
        js.write_text('import * as Effect from "effect/Effect";\nEffect.succeed(1);\n')
        reject(folder, ["effect-tsgo", "tsc@7.0.2", "-p", str(cfg), "--noEmit"], "floatingEffect")
    print(project, checksum, "verified", flush=True)


if __name__ == "__main__":
    for package in projects:
        audit(package)
