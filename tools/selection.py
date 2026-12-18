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
    raw = subprocess.run(["git","diff","--no-renames","--name-only","-z",base,"HEAD"],
                         stdout=subprocess.PIPE,check=False)
    return LANES if raw.returncode else changed(raw.stdout)


if __name__ == "__main__":
    selected = set() if os.environ.get("ADVISORY_ONLY") == "true" else choose(os.environ.get("BASE",""))
    scheduled = placement(selected)
    groups = [{"group":name,"os":"macos-15" if name=="mac" else "ubuntu-24.04"}
              for name, members in scheduled.items() if members]
    require(set().union(*scheduled.values()) == selected, "uncovered lane")
    require(sum(map(len, scheduled.values())) == len(selected), "duplicate lane")
    print("Selected", sorted(selected), "excluded", sorted(LANES - selected))
    with open(os.environ["GITHUB_OUTPUT"],"a") as out:
        print("selected="+json.dumps(sorted(selected)),file=out)
        print("run="+str(bool(groups)).lower(),file=out)
        print("matrix="+json.dumps({"include":groups}),file=out)
