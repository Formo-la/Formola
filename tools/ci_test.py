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
from lane import inputs, placement, plan, releases
from feedback import compilation
from selection import matrix
import protocol
from required import artifact, commands, verify


def plans():
    # Release packaging must move exactly once, including on partial selections.
    for bits in itertools.product([False, True], repeat=len(LANES)):
        selected = set(itertools.compress(sorted(LANES),bits))
        groups = placement(selected)
        require(set().union(*groups.values()) == selected
                and sum(map(len, groups.values())) == len(selected), "bad matrix")
        for scheduled in (False, True):
            products = releases(selected, scheduled=scheduled)
            jobs = matrix(selected, scheduled=scheduled)
            owners = {}
            stress = []
            for job in jobs:
                group = job["group"]
                steps = plan(group, groups[group], products=products[group], scheduled=scheduled)
                commands = [s["command"] for s in steps]
                packages = [c[-1] for c in commands if c[:2] == ["python3", "tools/package.py"]]
                if packages:
                    owners[group] = packages
                    require(job["os"] == "ubuntu-24.04" and
                            job["scope"].endswith("-" + "-".join(packages)), "wrong release scope")
                    require(commands[0] == ["python3", "tools/check.py", "--graph"],
                            "missing archive preflight")
                require(job["packages"] == bool(packages), "missing or unexpected upload")
                stress += [group for c in commands if c == ["python3","tests/stress.py","--full"]]
            expected = {}
            if "native" in selected:
                owner = "web" if {"powers", "web"} <= selected and not scheduled else "rust"
                expected[owner] = ["cli"]
                if "relay" in selected:
                    expected[owner].append("self-host")
            elif "relay" in selected:
                expected["services"] = ["self-host"]
            require(owners == expected, "misplaced, duplicate or missing release builds")
            require(stress == (["rust"] if scheduled and "native" in selected else []),
                    "wrong scheduled stress")
    require(["python3","tests/qualification.py"] in
            [s["command"] for s in plan("rust", {"native"})], "missing independent consumer")

    apple = plan("mac", {"mac"})
    require([s["command"] for s in apple[-3:]] == [
        ["cargo","build","--locked","-p","formola-cli"],
        ["cargo","build","--locked","-p","formola-sync","-p","formola-self-host","--bins"],
        ["python3","tests/native.py"],
    ] and apple[-1]["extra"] == {
        "TEST_SYNC_WORKER":"@target/debug/formola-sync",
        "TEST_SYNC_RELAY":"@target/debug/formola-self-host",
    }, "missing independent CLI or private worker exercise")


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
        ({"extra":{}},"unexpected extra"),
        ({"expected":1, "actual":1},"unexpected expected"), ({"seconds":float("nan")},"duration")
    ]:
        bad = deepcopy(good)
        bad["commands"][-1].update(change)
        rejects(lambda: replay(bad), error)


def bindings():
    schema = load(LOCAL/"schema.json")
    digest = load(LOCAL/"manifest.json")["schema.json"]
    table = protocol.TABLE.read_bytes()
    protocol.verify(schema, digest, table)
    # A well-formed, rehashed table generated for a different meaning must fail.
    changed = deepcopy(schema)
    changed["$defs"]["params.issue.create"]["required"].append("another")
    wrong = protocol.generate(changed, digest)
    rejects(lambda: protocol.verify(schema, digest, wrong), "stale protocol table")
    rejects(lambda: protocol.verify(schema, "0"*64, table), "stale protocol table")


def downloads():
    with tempfile.TemporaryDirectory() as tmp:
        cache = Path(tmp)/"registry/cache/index.crates.io-control"
        cache.mkdir(parents=True)
        (cache/"hex-0.4.3.crate").write_bytes(b"modified archive")
        rejects(lambda: verify_downloads(tmp), "cached crate checksum")


def compiler_reports():
    sample = dict(reason="compiler-artifact", package_id="path+file:///private",
                  target=dict(name="sample",kind=["lib"]),fresh=True)
    raw = [sample, {**sample, "fresh":False}, {**sample, "target":dict(name="sample",kind=["bin"])},
           dict(reason="build-finished",success=True)]
    require(compilation(map(json.dumps,raw)) ==
            dict(artifacts=3, rebuilt=1, repeated_targets=[["sample",2]]), "wrong build accounting")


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
    bindings()
    downloads()
    compiler_reports()
    budgets()
    print("512 lane sets, rehashed command changes, byte limits and wrong count checked")
