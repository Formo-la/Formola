"""Cheap negative controls for the plan and the independent aggregate runner."""
from copy import deepcopy
import hashlib
import itertools
import json
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import shutil

from audit import verify_downloads
from check import LANES, rejects, require, vectors, load, LOCAL, ROOT, governance
from cost import CLI_UNITS, GRAPH_LIMITS, build, compare, compilation
from feedback import units
from lane import inputs, placement, plan, releases
from selection import matrix
import protocol
from required import artifact, commands, verify


def snapshot():
    pin = load(ROOT / "governance/bible.lock")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        profile = root / pin["profile"]
        profile.parent.mkdir(parents=True)
        profile.touch()
        base = shutil.copytree(ROOT / pin["snapshot"], root / pin["snapshot"])
        check = lambda: governance(pin, root=root)
        check()
        extra = base / "unexpected"
        extra.touch()
        rejects(check, "snapshot mismatch")
        extra.unlink()
        book = base / "BIBLE.md"
        original = book.read_bytes()
        book.write_bytes(original + b" ")
        rejects(check, "snapshot mismatch")
        book.unlink()
        rejects(check, "snapshot mismatch")
        profile.write_bytes(original)
        book.symlink_to(profile)
        rejects(check, "unsafe entry")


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

    # The hosted journeys fail without the Workers that `journeys.mjs` serves.
    hosted = ["node","services/relay/journeys.mjs"]
    def served(steps):
        return [c[2:] for c in (s["command"] for s in steps) if c[:2] == hosted]
    joined = plan("services", placement(LANES)["services"])
    require(served(joined) == [["cargo","test","--locked","-p","formola-sync","--test","worker",
                                "--","--ignored","hosted::"]], "missing hosted worker journeys")
    tests = ["cargo","test","--locked","-p","formola-sync"]
    halves = ["python3","tools/beside.py",
              *tests,"--","--include-ignored","--skip","hosted::","--skip","e2e::team16_","+",
              *tests,"--lib","--","--include-ignored","e2e::team16_"]
    require([s["command"] for s in [*joined, *plan("rust", {"sync"})] if s["command"][:2] == halves[:2]]
            == [halves]*2, "a sync test nobody runs, or hosted journeys without a service")
    model = plan("rust", {"journeys"})
    require([c[:2] + c[-2:] for c in served(model)] == [["swift","test","--filter","AccountJourneyTests"]]
            and set(model[-1]["extra"]) == {"TEST_HELPER","TEST_SYNC_WORKER","TEST_SYNC_RELAY"},
            "missing account journeys of the Mac model")
    require({f"services/{name}" for name in ("accounts","publication","relay")} ==
            {s["cwd"] for s in model if s["command"] == ["npm","run","build"]}, "missing Worker")

    require([s["command"] for s in plan("mac", {"mac"})] == [
        ["python3","tools/check.py","--graph"], ["python3","tests/native.py"],
    ], "missing native exercise")


def beside():
    with tempfile.TemporaryDirectory() as tmp:
        def run(*words):
            return sp.run([sys.executable, ROOT/"tools/beside.py", *words], cwd=tmp, capture_output=True).returncode
        require(run("touch","one","+","touch","two words") == 0, "commands beside each other")
        require(run("false","+","touch","three") != 0, "a failure beside others is lost")
        require({p.name for p in Path(tmp).iterdir()} == {"one","two words","three"}, "a failure ends its neighbours")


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
        ({"extra":{"TEST_HELPER":"another"}},"unexpected extra"),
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
    record = dict(reason="compiler-artifact", package_id="path+file:///private",
                  target=dict(name="sample",kind=["lib"]),fresh=True)
    raw = [record, {**record, "fresh":False}, {**record, "target":dict(name="sample",kind=["bin"])},
           dict(reason="build-finished",success=True)]
    require(compilation(map(json.dumps,raw)) ==
            dict(artifacts=3, rebuilt=1, repeated_targets=[["sample",2]]), "wrong build accounting")

    unit = dict(name="sample",target="build-script (run)",start=1.25,duration=4,path="/private")
    timing = "const UNIT_DATA = "+json.dumps([unit])+"; unrelated"
    require(units(timing) == [["sample","build-script (run)",1.25,4]], "unsafe timing output")
    rejects(lambda: units(timing.replace("sample","/private")), "Invalid compiler timing")
    rejects(lambda: units(""), "Review Cargo timing format")

    # A new build-only dependency can grow the graph. A duplicate host
    # variant can grow the compiler workload without changing the graph.
    graph = {k:[["formola-"+k,"v0.1.0"]] for k in GRAPH_LIMITS}
    artifact(graph,None,None)
    rejects(lambda: artifact({**graph,"cli":graph["cli"]*2},None,None), "invalid graph")
    larger = graph["cli"] + [[f"z-{i:02}", "v0.1.0"] for i in range(GRAPH_LIMITS["cli"])]
    rejects(lambda: artifact({**graph,"cli":larger},None,None), "cli dependency graph")
    steps = [s for s in plan("rust", {"native"}) if "independent" in s["command"]]
    require(len(steps) == 1 and "--message-format=json-render-diagnostics" in steps[0]["command"],
            "independent build accounting disabled")
    row, = sample(steps)
    row["compiler"] = dict(artifacts=CLI_UNITS+1,rebuilt=0,repeated_targets=[])
    commands([row], steps)
    for change, reason in [({"artifacts":CLI_UNITS+2}, "CLI compiler units"),
                           ({"repeated_targets":[["serde_json",2]]}, "repeated CLI target"),
                           ({"rebuilt":CLI_UNITS+2}, "invalid CLI invalidation")]:
        bad = deepcopy(row)
        bad["compiler"].update(change)
        rejects(lambda: commands([bad],steps), reason)
    example = dict(case="identical",seconds=1,sampled_tree_rss=1,artifacts=CLI_UNITS,
                   rebuilt=0,repeated_targets=[])
    require(not build([example]), "clean repeat should pass")
    require(build([{**example,"rebuilt":1}]), "repeat invalidation missed")
    require(build([{**example,"case":"fresh check","repeated_targets":[["serde_json",2]]}]),
            "new check-time host variant missed")


def budgets():
    timing = dict(caches={"hit"}, first=90, seconds=480, allocated=1499, peak=12 << 30)
    require(not compare(**timing), "in-budget CI")
    for field, value in [("first",91), ("seconds",481), ("allocated",1500), ("peak",(12<<30)+1)]:
        require(compare(**{**timing,field:value}), "PERF-06 overrun missed")
    for mode, limit in [("miss",840), ("clean",2400)]:
        require(compare(**{**timing,"caches":{mode},"seconds":limit+1}), "wrong cache class")
    require(build([dict(case="private implementation",seconds=5.001,sampled_tree_rss=1)]),
            "PERF-05 edit overrun missed")
    web = plan("web", {"web"})
    require([s["command"][2] for s in web if s["command"][:2] == ["npm","run"]]
            == ["build","check:source","test:built"], "web must test the checked build")
    install = [s for s in web if s["command"][:2] == ["npm","ci"]]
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
    snapshot()
    plans()
    beside()
    receipts()
    bindings()
    downloads()
    compiler_reports()
    budgets()
    print(f"{2 ** len(LANES)} lane sets, rehashed command changes, byte limits and wrong count checked")
