"""GitHub Actions entry point. Renames include both paths. Unknown history runs all."""
import json
import os
import re
import subprocess

from check import LANES, changed, require
from lane import placement


def choose(base):
    if not re.fullmatch("[a-f0-9]{40}", base) or base == "0"*40:
        return LANES
    ancestor = subprocess.run(["git", "merge-base", base, "HEAD"], capture_output=True, text=True)
    if ancestor.returncode or ancestor.stdout.strip() != base:
        # A rewritten push may also remove work on the other side of the fork.
        return LANES
    raw = subprocess.run(["git","diff","--no-renames","--name-only","-z",base,"HEAD"],
                         stdout=subprocess.PIPE,check=False)
    if raw.returncode:
        return LANES
    selected = changed(raw.stdout)
    if selected != LANES:
        # Examples in otherwise editorial paths can depend on any product.
        for path in filter(lambda p: p.endswith(b".md"), raw.stdout.split(b"\0")):
            samples = []
            for rev in [base, "HEAD"]:
                blob = subprocess.run(["git", "show", rev + ":" + os.fsdecode(path)], capture_output=True)
                if blob.returncode:
                    if blob.returncode != 128:
                        return LANES
                samples.append(re.findall(rb"(?ms)^ *(?:`{3}|~{3}).*?^ *(?:`{3}|~{3})", blob.stdout))
            if samples[0] != samples[1]:
                return LANES
    return selected


if __name__ == "__main__":
    selected = set() if os.environ.get("ADVISORY_ONLY") == "true" else choose(os.environ.get("BASE",""))
    scheduled = placement(selected)
    groups = [{"group":name,"os":"macos-15" if name=="mac" else "ubuntu-24.04",
               "scope":"-".join(sorted(members)) +
                       ("-self-host" if name=="rust" and {"native","relay"} <= selected else "")}
              for name, members in scheduled.items() if members]
    require(set().union(*scheduled.values()) == selected, "uncovered lane")
    require(sum(map(len, scheduled.values())) == len(selected), "duplicate lane")
    print("Selected", sorted(selected), "excluded", sorted(LANES - selected))
    with open(os.environ["GITHUB_OUTPUT"],"a") as out:
        print("selected="+json.dumps(sorted(selected)),file=out)
        print("run="+str(bool(groups)).lower(),file=out)
        print("matrix="+json.dumps({"include":groups}),file=out)
