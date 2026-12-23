"""Run exactly one affected group from the repository root, without credentials."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile
import time

from cost import compilation

ROOT = Path(__file__).resolve().parents[1]
OUT = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
HOSTED = {"accounts", "publication", "relay"}
GROUPS = {"rust": {"native", "sync", "powers","publication-client","journeys"}, "web": {"web"},
          "services": HOSTED, "mac": {"mac"}}
REPORT = []
ENV = {**os.environ, "CF_SEND_TELEMETRY": "false", "NPM_CONFIG_FUND": "false",
       "NPM_CONFIG_AUDIT": "false", "CARGO_TERM_COLOR": "never"}


def run(*args, cwd=".", expect=0, extra=None, stdout=None):
    args = list(map(str, args))
    print("+", cwd, *args, flush=True)
    started = time.monotonic()
    # Only aggregate process samples. Never retain arguments from untrusted children.
    import psutil
    proc = sp.Popen(args, cwd=ROOT / cwd, env={**ENV, **(extra or {})}, stdout=stdout)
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
        try:
            proc.wait(timeout=0.1)
        except sp.TimeoutExpired:
            pass
    row = dict(command=args, cwd=cwd, expected=expect, actual=proc.returncode,
               seconds=round(time.monotonic()-started, 3), sampled_tree_rss=rss,
               sampled_link_rss=link_rss, link_samples=link)
    if args[:2] == ["npm", "ci"] and not proc.returncode:
        folder = ROOT / cwd / "node_modules"
        row["installed_bytes"] = sum(path.lstat().st_size for path in folder.rglob("*"))
    if args == ["npm","run","build"] and cwd.startswith("services/") and not proc.returncode:
        bundle = ROOT / cwd / ".cloudflare/output/v1/workers/default/bundle"
        row["bundle_gzip"] = sum(len(gzip.compress(p.read_bytes(), mtime=0))
                                 for p in bundle.rglob("*") if p.is_file())
    REPORT.append(row)
    print(json.dumps(row), flush=True)
    if proc.returncode != expect:
        raise SystemExit(f"Expected {expect}, received {proc.returncode}")


def placement(lanes):
    # When testing the Worker and Rust client together, use the runner that
    # already built both the native relay and the account example's MLS provider.
    groups = {name: members.intersection(lanes) for name, members in GROUPS.items()}
    if {"sync", "relay"}.issubset(lanes):
        groups["rust"].remove("sync")
        groups["services"].add("sync")
    return groups


def releases(lanes, *, scheduled=False):
    # Keep both Linux release graphs on one runner. Powers and plain native
    # together cost more than the browser checks, which have no Linux release.
    # The scheduled stress driver must be able to reuse the remapped CLI build.
    products = {name: [] for name in GROUPS}
    owner = "services"
    if "native" in lanes:
        owner = "web" if not scheduled and {"powers", "web"}.issubset(lanes) else "rust"
        products[owner].append("cli")
    if "relay" in lanes:
        products[owner].append("self-host")
    return products


def plan(group, selected, *, products=None, scheduled=False):
    """Use the same ordered command specifications at execution and aggregation."""
    steps = []
    if products is None:
        products = releases(selected, scheduled=scheduled)[group]

    def step(*args, cwd=".", expect=0, extra=None):
        steps.append(dict(command=list(args), cwd=cwd, expected=expect, extra=extra or {}))

    def cargo(action, *names, features="", suffix=()):
        args = ["cargo", action, "--locked"]
        for name in names:
            args.extend(["-p", f"formola-{name}"])
        if features:
            args.extend(["--features", features])
        if action == "clippy":
            args.extend(["--all-targets", "--no-deps", "--", "-D", "warnings"])
        step(*args, *suffix)

    def lint(*names, features=""):
        step("cargo", "fmt", *[arg for n in names for arg in ("-p", "formola-"+n)], "--", "--check")
        cargo("clippy", *names, features=features)

    def npm(directory, *steps):
        step("npm", "ci", "--ignore-scripts", cwd=directory)
        for command in steps:
            step("npm", "run", command, cwd=directory)

    def package():
        for product in products:
            step("python3","tools/package.py",product)

    def systems(selected, *, relay_built=False):
        if "native" in selected:
            step("python3","tools/audit.py","--graph")
            names = ("core", "protocol", "store", "cli")
            lint(*names)
            cargo("test", *names)
            cargo("build", "cli", "store", suffix=("--bin","formola","--example","independent",
                                                   "--message-format=json-render-diagnostics"))
            step("python3","tests/headless.py")
            step("python3","tests/qualification.py")
            step("python3","tests/stress.py","--debug")
            package()
        if "powers" in selected:
            lint("powers","github","cli",features="formola-powers/remote,formola-cli/powers,formola-github/https")
            step("python3","contracts/machine/v1/check.py")
            cargo("test","github",features="https")
            cargo("build","cli",features="powers")
            cargo("build","powers",suffix=("--example","discovery"))
            binary = "@target/debug/formola"
            npm("contracts/extensions/probes")
            step("python3","contracts/extensions/check_mcp.py",binary)
            step("python3","contracts/extensions/check_mcp.py",binary,"--broken",expect=42)
            step("node","contracts/extensions/probes/check_mcp.mjs",binary)
            step("python3","contracts/extensions/probes/controller.py",binary)
            step("cargo","test","--locked","-p","formola-powers","--features","remote",
                "--","--include-ignored", extra={"FORMOLA_TEST_BRIDGE":"@target/debug/examples/discovery"})
        if "publication-client" in selected:
            lint("publication",features="https")
            cargo("test","publication",features="https")
        if "sync" in selected:
            lint("sync")
            if not relay_built:
                cargo("build","self-host")
            # Sixteen devices of one group mostly wait for the server's quota, so the other
            # tests run meanwhile. The hosted journeys need the built Workers and run where those are.
            tests = ["cargo","test","--locked","-p","formola-sync"]
            step("python3","tools/beside.py",
                 *tests,"--","--include-ignored","--skip","hosted::","--skip","e2e::team16_","+",
                 *tests,"--lib","--","--include-ignored","e2e::team16_",
                 extra={"FORMOLA_SELF_HOST":"@target/debug/formola-self-host"})
            step("cargo","run","--locked","-p","formola-sync","--example","age_vectors","--","@age-testkit")

    def journeys():
        """The Mac app's model with real accounts and a GitHub that exists only here.
        Nothing in it needs a Mac, and Linux runners are never scarce."""
        step("bash","services/build-policy.sh")
        for name in sorted(HOSTED):
            npm(f"services/{name}","build")
        # As on the Mac, build the helper before any optional dependency.
        cargo("build","cli")
        step("python3","tools/beside.py",
             "cargo","build","--locked","-p","formola-sync","-p","formola-self-host","--bins","+",
             "swift","build","--build-tests","--package-path","apps/mac")
        step("node","services/relay/journeys.mjs","swift","test","--skip-build","--parallel",
             "--package-path","apps/mac","--filter","AccountJourneyTests",extra={
                 "TEST_HELPER":"@target/debug/formola",
                 "TEST_SYNC_WORKER":"@target/debug/formola-sync",
                 "TEST_SYNC_RELAY":"@target/debug/formola-self-host"})

    def services(selected):
        if "relay" in selected:
            lint("self-host")
            cargo("test","self-host")
            cargo("build","self-host")
            package()
            step("python3","services/self-host/probe.py","@target/debug/formola-self-host")
            step("python3","services/capacity.py")
            step("bash","services/build-policy.sh")
        for name in sorted(selected):
            npm(f"services/{name}","types","check","test","build","dry")
            step("python3","-c",f"import verify; verify.audit('{name}')",cwd="services")
        if selected == HOSTED:
            step("services/relay/node_modules/.bin/biome","ci","--config-path=services/relay/biome.json","services/boundary.ts","services/host-schema.ts")
            # One build of the two cross-language drivers, sharing the native crypto provider.
            cargo("build","sync","publication",features="formola-publication/https",
                  suffix=("--example","account_fixture","--example","hosted_fixture"))
            step("node","services/relay/integration.mjs","--account-fixture",
                 "@target/debug/examples/account_fixture","--account-pairing")
            step("node","services/relay/integration.mjs","--publication-fixture")
            step("node","services/relay/journeys.mjs","cargo","test","--locked","-p","formola-sync",
                 "--test","worker","--","--ignored","hosted::")

    if selected - {"accounts", "publication"}:
        step("python3","tools/check.py","--graph")
    if group == "rust":
        systems(selected)
        if "journeys" in selected:
            journeys()
    elif group == "services":
        services(selected & HOSTED)
        if "sync" in selected:
            systems({"sync"}, relay_built="relay" in selected)
    elif group == "web":
        package()
        lint("web")
        cargo("test","web")
        # The release, type checks and offline tests must use the same bindings.
        npm("apps/web","build","check:source","test:built")
        step("node","apps/web/test/raster.mjs")
    elif group == "mac":
        # Builds the programs and the Swift tests itself, side by side.
        step("python3","tests/native.py")
    if group == "rust" and "native" in selected and scheduled:
        # Reuse the package job's remapped release units for the stress binaries.
        step("cargo","build","--locked","-p","formola-cli","-p","formola-store",
             "--release","--bin","formola","--example","store_perf",
             extra={"CARGO_ENCODED_RUSTFLAGS":"@release-flags"})
        step("python3","tools/runtime.py","S")
        step("python3","tests/stress.py","--full")
    return steps


def resolve(value):
    if value == "@release-flags":
        from package import release_flags
        return release_flags()
    if value == "@age-testkit":
        registry = Path(os.getenv("CARGO_HOME",Path.home()/".cargo"))/"registry/src"
        fixtures, = registry.glob("index*/age-0.13.0/tests/testdata/testkit")
        return str(fixtures)
    return value.replace("@target/", str(OUT)+"/")


def inputs():
    files = sp.check_output(["git", "ls-files", "-z", "--", "Cargo.lock", "rust-toolchain.toml",
                             "governance/bible.lock", "contracts", "tools", ".github", ".cargo",
                             "*/package-lock.json"], cwd=ROOT)
    return {p: hashlib.sha256((ROOT/p).read_bytes()).hexdigest()
            for p in files.decode().split("\0") if p}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("group", choices=GROUPS)
    parser.add_argument("--lanes", type=json.loads)
    args = parser.parse_args()
    selected = GROUPS[args.group] if args.lanes is None else placement(args.lanes)[args.group]
    if not selected or not __debug__:
        raise SystemExit("No selected checks or assertions disabled")
    scheduled = os.getenv("GITHUB_EVENT_NAME") == "schedule"
    products = releases(args.lanes or selected, scheduled=scheduled)[args.group]
    manifest = dict(completed=False, image=os.getenv("ImageVersion","unknown"),
                    group=args.group, commit=sp.check_output(["git","rev-parse","HEAD"],text=True).strip(),
                    run=os.getenv("GITHUB_RUN_ID"), attempt=os.getenv("GITHUB_RUN_ATTEMPT"),
                    base=os.getenv("BASE",""), inputs=inputs(), lanes=sorted(selected),
                    cache=os.getenv("CACHE_MATCH","unclassified"), commands=REPORT)
    out = ROOT/".local/evidence"
    try:
        for step in plan(args.group, selected, products=products, scheduled=scheduled):
            extra = {k:resolve(v) for k,v in step["extra"].items()}
            prior = len(REPORT)
            try:
                args = list(map(resolve,step["command"]))
                if "--message-format=json-render-diagnostics" in args:
                    # Keep diagnostics on stderr and Cargo's absolute paths local.
                    with tempfile.TemporaryFile() as messages:
                        run(*args,cwd=step["cwd"],expect=step["expected"],extra=extra,stdout=messages)
                        messages.seek(0)
                        REPORT[-1]["compiler"] = compilation(messages)
                        print("CLI and independent consumer", REPORT[-1]["compiler"])
                else:
                    run(*args, cwd=step["cwd"], expect=step["expected"], extra=extra)
            finally:
                if len(REPORT) > prior:
                    REPORT[-1].update(command=step["command"], extra=step["extra"])
        manifest["completed"] = True
    finally:
        manifest["artifacts"] = sorted(p.stem for p in out.glob("*.json"))
        data = json.dumps(manifest,sort_keys=True,indent=2).encode()+b"\n"
        out.mkdir(parents=True,exist_ok=True)
        (out/(hashlib.sha256(data).hexdigest()+".json")).write_bytes(data)


if __name__ == "__main__":
    main()
