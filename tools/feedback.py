"""Time the CLI edit loop in isolated tracked-only copies with verified downloads."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess as sp
import tempfile

from cost import compilation
from lane import REPORT, ROOT, run


def units(report):
    # The timing report from pinned Cargo 1.100.1 mixes unit data and local
    # paths. Decode the data array only. Never evaluate the report as script.
    _, separator, body = report.partition("const UNIT_DATA = ")
    if not separator:
        raise ValueError("Review Cargo timing format")
    rows, _ = json.JSONDecoder().raw_decode(body.lstrip())
    samples = []
    for row in rows:
        name = row["name"]
        elapsed = [row["start"], row["duration"]]
        if (not re.fullmatch(r"[A-Za-z0-9_-]+", name)
                or not all(type(t) in (int,float) and 0 <= t < float("inf") for t in elapsed)):
            raise ValueError("Invalid compiler timing")
        target = row["target"].strip()
        kind = target if target in ("build-script", "build-script (run)") else (
            "check" if target.endswith("(check)") else "compile")
        samples.append([name, kind, *elapsed])
    return samples


def probe(base, target, case, command, jobs, *suffix):
    prior = len(REPORT)
    with tempfile.TemporaryFile() as messages:
        start = os.times()
        try:
            run("cargo",command,"--locked","--offline","-p","formola-cli","--timings",
                "--message-format=json-render-diagnostics",*suffix,stdout=messages,
                cwd=str(base),extra={"CARGO_TARGET_DIR":str(target), "CARGO_BUILD_JOBS":str(jobs)})
        finally:
            if len(REPORT) > prior:
                end = os.times()
                REPORT[prior].update(case=case, cwd="disposable",
                    child_cpu_seconds=round(end.children_user + end.children_system
                                            - start.children_user - start.children_system, 3))
        messages.seek(0)
        REPORT[prior].update(compilation(messages))
        report = (target/"cargo-timings/cargo-timing.html").read_text()
        REPORT[prior]["units"] = units(report)


def edit(file, old, new):
    text = file.read_text()
    if text.count(old) != 1:
        raise ValueError("Outdated edit probe")
    file.write_text(text.replace(old,new))


def series(args, result):
    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp)
        digest = hashlib.sha256()
        entries = sp.check_output(["git","ls-files","-z"],cwd=ROOT).decode().split("\0")
        for key in filter(bool,entries):
            dest = base/key
            dest.parent.mkdir(parents=True,exist_ok=True)
            shutil.copy2(ROOT/key,dest)
            digest.update(key.encode()+b"\0"+hashlib.sha256(dest.read_bytes()).digest())
        result["sources"] = digest.hexdigest()
        target = args.warm_target or base/"target"
        check = args.warm_target or base/"check"
        initial = "clean"
        if args.warm_target:
            initial = "existing dependencies" if (target/"debug/formola").is_file() else "prime dependencies"
        probe(base,target,initial,"build",args.jobs)
        probe(base,target,"identical","build",args.jobs)
        probe(base,check,"cached check" if args.warm_target else "fresh check","check",args.jobs)
        probe(base,check,"identical check","check",args.jobs)
        main = base/"apps/cli/src/main.rs"
        edit(main,"No results on this page.","This page has no results.")
        probe(base,target,"private implementation","build",args.jobs)
        probe(base,check,"incremental check","check",args.jobs)
        api = base/"crates/formola-protocol/src/lib.rs"
        for file in [api,*(base/"apps/cli/src").glob("*.rs")]:
            file.write_text(file.read_text().replace("exit_code(","command_exit_code("))
        if "command_exit_code(" not in api.read_text() or "command_exit_code(" not in main.read_text():
            raise ValueError("Public API probe did not change a consumer")
        probe(base,target,"public protocol API and client","build",args.jobs)
        if not args.warm_target and not args.dev_only:
            probe(base,target,"release","build",args.jobs,"--release")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--series", type=int, default=5)
    parser.add_argument("--jobs", type=int, default=4, choices=(1,2,4))
    parser.add_argument("--warm-target", type=Path, help="Reuse a dedicated probe target. Skip release.")
    parser.add_argument("--dev-only", action="store_true", help="Omit the release measurement.")
    args = parser.parse_args()
    if args.warm_target:
        args.warm_target = args.warm_target.resolve()
    if not 1 <= args.series <= 10:
        parser.error("series out of range")
    for key in ("RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS",
                "CARGO_BUILD_BUILD_DIR", "CARGO_PROFILE_DEV_DEBUG", "CARGO_INCREMENTAL"):
        if os.getenv(key):
            parser.error("Use the default profile without "+key)
    for index in range(args.series):
        result = dict(commit=sp.check_output(["git","rev-parse","HEAD"],text=True,cwd=ROOT).strip(),
                      probe=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                      rustc=sp.check_output(["rustc","-Vv"],text=True).strip(),
                      cargo=sp.check_output(["cargo","-V"],text=True).strip(), system=platform.system(),
                      kernel=platform.release(), free_bytes=shutil.disk_usage(tempfile.gettempdir()).free,
                      iteration=index, jobs=args.jobs, results=REPORT, completed=False)
        try:
            series(args,result)
            result["completed"] = True
        finally:
            data = json.dumps(result,indent=2,sort_keys=True).encode()+b"\n"
            out = ROOT/".local/evidence"
            out.mkdir(exist_ok=True,parents=True)
            (out/(hashlib.sha256(data).hexdigest()+".json")).write_bytes(data)
            REPORT.clear()
