"""Cheap negative controls for the plan and the independent aggregate runner."""
from copy import deepcopy
import hashlib
import itertools
import json
from pathlib import Path
import tempfile

from audit import verify_downloads
from check import LANES, rejects, require, vectors, load, LOCAL
from cost import build, compare
from lane import inputs, placement, plan
from required import artifact, commands, verify


def plans():
    # Release packaging must move exactly once, including on partial selections.
    for bits in itertools.product([False, True], repeat=len(LANES)):
        selected = set(itertools.compress(sorted(LANES),bits))
        groups = placement(selected)
        require(set().union(*groups.values()) == selected
                and sum(map(len, groups.values())) == len(selected), "bad matrix")
        paired = {"native","relay"} <= selected
        jobs = [s["command"] for k,v in groups.items() if v
                for s in plan(k,v,paired=paired,scheduled=True)]
        require(jobs.count(["python3","tools/package.py","self-host"]) == int("relay" in selected),
                "wrong number of relay packages")
        require(jobs.count(["python3","tests/stress.py","--full"]) == int("native" in selected),
                "missing full stress")
    require(["python3","tests/qualification.py"] in
            [s["command"] for s in plan("rust", {"native"})], "missing independent consumer")


def sample(steps):
    return [dict(step, actual=step["expected"], seconds=.25, sampled_tree_rss=10,
                 sampled_link_rss=0, link_samples=0) for step in steps]


def receipts():
    good = dict(commit="a"*40, group="mac", lanes=["mac"], completed=True,
                cache="miss", run="42", attempt="1", base="b"*40, inputs=inputs(),artifacts=[],
                commands=sample(plan("mac",{"mac"})))

    def replay(data):
        with tempfile.TemporaryDirectory() as tmp:
            raw = json.dumps(data).encode()
            (Path(tmp)/(hashlib.sha256(raw).hexdigest()+".json")).write_bytes(raw)
            verify(Path(tmp), {"mac"}, good["commit"], run="42", attempt="1", base=good["base"])

    replay(good)
    for change, error in [
        ({"group":"web"},"unexpected, missing"), ({"inputs":{}},"wrong run"),
        ({"attempt":"2"},"wrong run"), ({"completed":False},"wrong or incomplete"),
        ({"commands":good["commands"][:-1]},"incomplete command")
    ]:
        rejects(lambda: replay({**good,**change}), error)
    for change, error in [
        ({"command":["true"]},"unexpected command"), ({"actual":1},"unexpected actual"),
        ({"expected":1, "actual":1},"unexpected expected"), ({"seconds":float("nan")},"duration")
    ]:
        bad = deepcopy(good)
        bad["commands"][-1].update(change)
        rejects(lambda: replay(bad), error)


def downloads():
    with tempfile.TemporaryDirectory() as tmp:
        cache = Path(tmp)/"registry/cache/index.crates.io-control"
        cache.mkdir(parents=True)
        (cache/"hex-0.4.3.crate").write_bytes(b"modified archive")
        rejects(lambda: verify_downloads(tmp), "cached crate checksum")


def budgets():
    timing = dict(caches={"hit"}, first=90, seconds=480, allocated=1499, peak=12 << 30)
    require(not compare(**timing), "in-budget CI")
    for field, value in [("first",91), ("seconds",481), ("allocated",1500), ("peak",(12<<30)+1)]:
        require(compare(**{**timing,field:value}), "PERF-06 overrun missed")
    for mode, limit in [("miss",840), ("clean",2400)]:
        require(compare(**{**timing,"caches":{mode},"seconds":limit+1}), "wrong cache class")
    require(build([dict(case="private implementation",seconds=5.001,sampled_tree_rss=1)]),
            "PERF-05 edit overrun missed")
    install = [s for s in plan("web", {"web"}) if s["command"][:2] == ["npm","ci"]]
    rows = sample(install)
    rows[0]["installed_bytes"] = 1 << 30
    commands(rows, install)
    rows[0]["installed_bytes"] += 1
    rejects(lambda: commands(rows, install), "PERF-05")
    worker = [s for s in plan("services", {"relay"}) if s["command"] == ["npm", "run", "build"]]
    rows = sample(worker)
    rows[0]["bundle_gzip"] = (1 << 20) + 1
    rejects(lambda: commands(rows, worker), "PERF-01 Worker")
    cli = dict(program="formola",lock="test",binary=10 << 20,download=6 << 20,
               installed=15 << 20,sha256="1"*64,executable="2"*64,proposed_size_check=True)
    artifact(cli,None,"test")
    cli["binary"] += 1
    rejects(lambda: artifact(cli,None,"test"), "PERF-01 CLI")
    cases = load(LOCAL/"vectors.json")
    cases["expect"]["V5"]["open"] += 1
    rejects(lambda: vectors(load(LOCAL/"schema.json"), cases), "wrong count")


if __name__ == "__main__":
    plans()
    receipts()
    downloads()
    budgets()
    print("512 lane sets, rehashed command changes, byte limits and wrong count checked")
