"""Run exactly one affected group from the repository root, without credentials."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
OUT = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
HOSTED = {"accounts", "publication", "relay"}
GROUPS = {"rust": {"native", "sync", "powers","publication-client"}, "web": {"web"},
          "services": HOSTED, "mac": {"mac"}}
REPORT = []
ENV = {**os.environ, "CF_SEND_TELEMETRY": "false", "NPM_CONFIG_FUND": "false",
       "NPM_CONFIG_AUDIT": "false", "CARGO_TERM_COLOR": "never"}


def run(*args, cwd=".", expect=0, extra=None):
    args = list(map(str, args))
    print("+", cwd, *args, flush=True)
    started = time.monotonic()
    # Only aggregate process samples. Never retain arguments from untrusted children.
    import psutil
    proc = sp.Popen(args, cwd=ROOT / cwd, env={**ENV, **(extra or {})})
    root = psutil.Process(proc.pid)
    rss = 0
    link = 0
    link_rss = 0
    while proc.poll() is None:
        try:
            group = [root, *root.children(recursive=True)]
            memory = 0
            linking = 0
            for process in group:
                try:
                    value = process.memory_info().rss
                    memory += value
                    if process.name() in {"ld", "ld.lld", "ld.bfd", "rust-lld", "ld.gold", "ld64"}:
                        linking += value
                except psutil.Error:
                    pass
            rss = max(rss, memory)
            link_rss = max(link_rss, linking)
            link += int(linking > 0)
        except psutil.Error:
            pass
        time.sleep(0.1)
    row = dict(command=args, cwd=cwd, expected=expect, actual=proc.returncode,
               seconds=round(time.monotonic()-started, 3), sampled_tree_rss=rss,
               sampled_link_rss=link_rss, link_samples=link)
    REPORT.append(row)
    print(json.dumps(row), flush=True)
    if proc.returncode != expect:
        raise SystemExit(f"Expected {expect}, received {proc.returncode}")


def cargo(action, *names, features="", suffix=()):
    args = ["cargo", action, "--locked"]
    for name in names:
        args.extend(["-p", f"formola-{name}"])
    if features:
        args.extend(["--features", features])
    if action == "clippy":
        args.extend(["--all-targets", "--no-deps", "--", "-D", "warnings"])
    run(*args, *suffix)


def lint(*names, features=""):
    run("cargo", "fmt", *[arg for n in names for arg in ("-p", "formola-"+n)], "--", "--check")
    cargo("clippy", *names, features=features)


def npm(directory, *steps):
    run("npm", "ci", "--ignore-scripts", cwd=directory)
    for step in steps:
        run("npm", "run", step, cwd=directory)


def placement(lanes):
    # When testing the Worker and Rust client together, use the runner that
    # already built both the native relay and the account example's MLS provider.
    groups = {name: members.intersection(lanes) for name, members in GROUPS.items()}
    if {"sync", "relay"}.issubset(lanes):
        groups["rust"].remove("sync")
        groups["services"].add("sync")
    return groups


def systems(selected, *, relay_built=False):
    if "native" in selected:
        run("python3","tools/audit.py","--graph")
        names = ("core", "protocol", "store", "cli")
        lint(*names)
        cargo("test", *names)
        cargo("build", "cli", "store", suffix=("--bin","formola","--example","independent"))
        run("python3","tests/headless.py")
        run("python3","tests/stress.py","--debug")
        run("python3","tools/package.py", "cli")
    if "powers" in selected:
        lint("powers","github","cli",features="formola-powers/remote,formola-cli/powers,formola-github/https")
        run("python3","contracts/machine/v1/check.py")
        cargo("test","github",features="https")
        cargo("build","cli",features="powers")
        cargo("build","powers",suffix=("--example","discovery"))
        binary = OUT / "debug/formola"
        npm("contracts/extensions/probes")
        run("python3","contracts/extensions/check_mcp.py",binary)
        run("python3","contracts/extensions/check_mcp.py",binary,"--broken",expect=42)
        run("node","contracts/extensions/probes/check_mcp.mjs",binary)
        run("python3","contracts/extensions/probes/controller.py",binary)
        run("cargo","test","--locked","-p","formola-powers","--features","remote",
            "--","--include-ignored", extra={"FORMOLA_TEST_BRIDGE":str(OUT/"debug/examples/discovery")})
    if "publication-client" in selected:
        lint("publication",features="https")
        cargo("test","publication",features="https")
    if "sync" in selected:
        lint("sync")
        if not relay_built:
            cargo("build","self-host")
        run("cargo","test","--locked","-p","formola-sync","--","--include-ignored",
            extra={"FORMOLA_SELF_HOST":str(OUT/"debug/formola-self-host")})

        registry = Path(os.getenv("CARGO_HOME",Path.home()/".cargo"))/"registry/src"
        fixtures, = registry.glob("index*/age-0.13.0/tests/testdata/testkit")
        run("cargo","run","--locked","-p","formola-sync","--example","age_vectors","--",fixtures)


def services(selected):
    if "relay" in selected:
        lint("self-host")
        cargo("test","self-host")
        cargo("build","self-host")
        run("python3","tools/package.py","self-host")
        run("python3","services/self-host/probe.py",OUT/"debug/formola-self-host")
        run("python3","services/capacity.py")
        run("bash","services/build-policy.sh")
    for name in sorted(selected):
        npm(f"services/{name}","types","check","test","build","dry")
        run("python3","-c",f"import verify; verify.audit('{name}')",cwd="services")
    if selected == HOSTED:
        run("services/relay/node_modules/.bin/biome","ci","--config-path=services/relay/biome.json","services/boundary.ts","services/host-schema.ts")
        # One build of the two cross-language drivers, sharing the native crypto provider.
        cargo("build","sync","publication",features="formola-publication/https",
              suffix=("--example","account_fixture","--example","hosted_fixture"))
        run("node","services/relay/integration.mjs","--account-fixture",OUT/"debug/examples/account_fixture")
        run("node","services/relay/integration.mjs","--publication-fixture")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("group", choices=GROUPS)
    parser.add_argument("--lanes", type=json.loads)
    args = parser.parse_args()
    selected = GROUPS[args.group]
    if args.lanes is not None:
        selected = placement(args.lanes)[args.group]
    if not selected or not __debug__:
        raise SystemExit("No selected checks or assertions disabled")
    completed = False
    try:
        if selected - {"accounts", "publication"}:
            run("python3","tools/check.py","--graph")
        if args.group == "rust":
            systems(selected)
        elif args.group == "services":
            services(selected & HOSTED)
            if "sync" in selected:
                systems({"sync"}, relay_built="relay" in selected)
        elif args.group == "web":
            lint("web")
            cargo("test","web")
            npm("apps/web","check","test")
            run("node","apps/web/test/raster.mjs")
        else:
            cargo("build","cli")
            run("python3","tests/native.py")
        if args.group == "rust" and "native" in selected and os.getenv("GITHUB_EVENT_NAME") == "schedule":
            cargo("build","cli","store",suffix=("--release","--bin","formola","--example","store_perf"))
            run("python3","tools/runtime.py","S")
            run("python3","tests/stress.py","--full")
        completed = True
    finally:
        for row in REPORT:
            row["command"] = [arg.replace(str(ROOT),".").replace(str(Path.home()),"~") for arg in row["command"]]
        manifest = dict(completed=completed, image=os.getenv("ImageVersion","unknown"),
                        group=args.group, commit=sp.check_output(["git","rev-parse","HEAD"],text=True).strip(),
                        lanes=sorted(selected), cache=os.getenv("CACHE_MATCH","unclassified"),
                        inputs={p:hashlib.sha256(Path(p).read_bytes()).hexdigest()
                                for p in ["Cargo.lock","governance/bible.lock","contracts/local/v2/manifest.json"]},
                        commands=REPORT)
        data = json.dumps(manifest,sort_keys=True,indent=2).encode()+b"\n"
        out = ROOT/".local/evidence"
        out.mkdir(parents=True,exist_ok=True)
        (out/(hashlib.sha256(data).hexdigest()+".json")).write_bytes(data)


if __name__ == "__main__":
    main()
