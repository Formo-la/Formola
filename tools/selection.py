"""GitHub Actions entry point. Renames include both paths. Unknown history runs all."""
import json
import os
import re
import subprocess

from check import LANES, changed, require
from lane import GROUPS


def choose(base):
    if not re.fullmatch("[a-f0-9]{40}", base) or base == "0"*40:
        return LANES
    raw = subprocess.run(["git","diff","--no-renames","--name-only","-z",base,"HEAD"],
                         stdout=subprocess.PIPE,check=False)
    return LANES if raw.returncode else changed(raw.stdout)


if __name__ == "__main__":
    selected = set() if os.environ.get("ADVISORY_ONLY") == "true" else choose(os.environ.get("BASE",""))
    groups = [{"group":name,"os":"macos-15" if name=="mac" else "ubuntu-24.04"}
              for name, members in GROUPS.items() if members & selected]
    require(selected.issubset(set().union(*GROUPS.values())), "uncovered lane")
    print("Selected", sorted(selected), "excluded", sorted(LANES - selected))
    with open(os.environ["GITHUB_OUTPUT"],"a") as out:
        print("selected="+json.dumps(sorted(selected)),file=out)
        print("run="+str(bool(groups)).lower(),file=out)
        print("matrix="+json.dumps({"include":groups}),file=out)
