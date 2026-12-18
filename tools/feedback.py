"""Paired edit probe in an isolated, tracked-only copy. No production source mutations."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import tempfile

from lane import REPORT, ROOT, run


def probe(base, case, command, suffix=()):
    prior=len(REPORT)
    run("cargo",command,"--locked","--offline","-p","formola-cli","--timings",*suffix,
        cwd=str(base),extra={"CARGO_TARGET_DIR":str(working_target or base/"target"),"CARGO_BUILD_JOBS":"4"})
    REPORT[prior]["case"]=case
    REPORT[prior]["cwd"]="disposable"


def edit(file,old,new):
    text=file.read_text()
    if text.count(old)!=1:
        raise ValueError("Outdated edit probe")
    file.write_text(text.replace(old,new))


def series():
    with tempfile.TemporaryDirectory() as temp:
        base=Path(temp)
        entries=sp.check_output(["git","ls-files","-z"],cwd=ROOT).decode().split("\0")
        for key in filter(bool,entries):
            dest=base/key
            dest.parent.mkdir(parents=True,exist_ok=True)
            shutil.copy2(ROOT/key,dest)
        probe(base,"existing dependencies" if working_target else "clean","build")
        probe(base,"identical","build")
        main=base/"apps/cli/src/main.rs"
        edit(main,"No results on this page.","This page has no results.")
        probe(base,"private implementation","build")
        api=base/"crates/formola-protocol/src/lib.rs"
        for file in [api,*list((base/"apps/cli/src").glob("*.rs"))]:
            file.write_text(file.read_text().replace("exit_code(","command_exit_code("))
        if "command_exit_code(" not in api.read_text() or "command_exit_code(" not in main.read_text():
            raise ValueError("Public API probe did not change a consumer")
        probe(base,"public protocol API and client","build")
        probe(base,"check","check")
        probe(base,"identical check","check")
        if not working_target:
            probe(base,"release","build",("--release",))


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--series",type=int,default=5)
    parser.add_argument("--warm-target",type=Path,help="Reuse an isolated target for dev probes. Skip clean and release.")
    args=parser.parse_args()
    working_target = args.warm_target.resolve() if args.warm_target else None
    if not 1<=args.series<=10:
        parser.error("series out of range")
    for index in range(args.series):
        series()
        result={"commit":sp.check_output(["git","rev-parse","HEAD"],text=True).strip(),
                "iteration":index,"results":REPORT}
        data=json.dumps(result,indent=2,sort_keys=True).encode()+b"\n"
        out=ROOT/".local/evidence"
        out.mkdir(exist_ok=True,parents=True)
        (out/(hashlib.sha256(data).hexdigest()+".json")).write_bytes(data)
        REPORT.clear()
