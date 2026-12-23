"""Cheap negative controls for the plan and the independent aggregate runner."""
from contextlib import redirect_stdout
from copy import deepcopy
import hashlib
import io
import itertools
import json
import os
from pathlib import Path
import re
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
from required import artifact, commands, decide, verify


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
                 sampled_link_rss=0, link_samples=0, installed_bytes=1, bundle_gzip=1,
                 compiler=dict(artifacts=1, rebuilt=0, repeated_targets=[])) for step in steps]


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
        ({"group":"web"},"unexpected evidence"), ({"inputs":{}},"wrong run"),
        ({"attempt":"2"},"unexpected evidence"), ({"completed":False},"wrong or incomplete"),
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
    # The first recorded run stays replayable, as docs/systems/results.md describes.
    first = (ROOT/"docs/systems/runs", LANES-{"journeys"}, "d56cb028f810d19a5271f54a7172cff79f7857f6")
    verify(*first)
    rejects(lambda: verify(*first[:2], "c"*40), "wrong or incomplete")


def digest(data):
    return hashlib.sha256(json.dumps(data).encode()).hexdigest()


def records(lanes, lock, *, scheduled=False):
    """What each group leaves beside its receipt when it passes."""
    asset = dict(bytes=1, gzip=1, sha256="1"*64)
    page = {name:asset for name in ("client.js","worker.js","formola_web_bg.wasm","NOTICE.txt")}
    package = dict(lock=lock, sha256="2"*64, executable="3"*64, binary=1, download=1, installed=1)
    programs = {"cli":"formola", "self-host":"formola-self-host"}

    def stress(size, seconds, profile):
        return dict(size=size, target_seconds=seconds, load_us=seconds*1_000_000, profile=profile, lock=lock,
                    head="a"*40, exit=0, reopened=True, attempts=[1], clients=8, head_delta=1, checked_receipts=1,
                    max_reserved_per_second=50, count=dict(accepted=1, stale=1, cancelled=1, reconciled=1))

    left = {group:[{**package, "program":programs[name]} for name in names]
            for group, names in releases(lanes, scheduled=scheduled).items()}
    if "web" in lanes:
        left["web"] += [dict(assets=page), dict(assets={**page, "open":asset})]
    if "native" in lanes:
        left["rust"] += [{k:[["formola-"+k,"v0.1.0"]] for k in GRAPH_LIMITS}, stress("one",5,"debug")]
        if scheduled:
            left["rust"] += [stress("M",900,"release"), dict(fixture=dict(issues=100), warm_launch_us=[1]*100)]
    return left


def attempts():
    """A repeated lane counts as it ran last, and the others as they ran before."""
    known = inputs()

    def ran(group, attempt, *, lanes=LANES, scheduled=False, **change):
        members, products = placement(lanes)[group], releases(lanes, scheduled=scheduled)[group]
        beside = records(lanes, known["Cargo.lock"], scheduled=scheduled)[group]
        receipt = dict(commit="a"*40, group=group, lanes=sorted(members), completed=True, run="42",
                       attempt=str(attempt), base="b"*40, inputs=known, cache="clean" if scheduled else "hit",
                       artifacts=sorted(map(digest, beside)),
                       commands=sample(plan(group, members, products=products, scheduled=scheduled)))
        return {f"evidence-{group}-{attempt}":[{**receipt, **change}, *beside]}

    def final(attempt, *artifacts, lanes=LANES, said=None, contracts="success", checks="success",
              event="pull_request", spoil=lambda reports: None):
        env = dict(LANES=json.dumps(sorted(lanes if said is None else said)), CONTRACTS=contracts, RESULT=checks,
                   GITHUB_SHA="a"*40, GITHUB_RUN_ID="42", GITHUB_RUN_ATTEMPT=str(attempt), BASE="b"*40,
                   GITHUB_EVENT_NAME=event)
        found = {name:files for artifact in artifacts for name, files in artifact.items()}
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()) as output:
            reports = Path(tmp)/"reports"
            for name, files in found.items():
                # GitHub unpacks a single artifact without the folder of its name.
                place = reports/name if len(found) > 1 else reports
                place.mkdir(parents=True)
                for data in files:
                    (place/(digest(data)+".json")).write_bytes(json.dumps(data).encode())
            spoil(reports)
            return decide(env, set(lanes), reports), output.getvalue().count("::notice::")

    mac, rust, services, web = first = [ran(group,1) for group in ("mac","rust","services","web")]
    once = dict(mac=1, rust=1, services=1, web=1)
    failed = dict(completed=False, commands=[])
    page = web["evidence-web-1"][-1]

    # The lane that got no machine ran alone, or only this check was repeated.
    require(final(2, ran("mac",2), rust, services, web) == ({**once,"mac":2}, 1), "a repeated lane is lost")
    require(final(3, *first) == (once, 0), "earlier evidence is lost")
    # What a lane left before it ran again doesn't matter, complete or not.
    require(final(3, mac, rust, services, ran("web",1,**failed), {"evidence-web-2":[dict(lanes="?"), page]},
                  ran("web",3)) == ({**once,"web":3}, 1), "a stale lane counts")
    for lane, group in [("mac","mac"), ("web","web"), ("native","rust")]:
        alone = [ran(group, attempt, lanes={lane}) for attempt in (1,2)]
        require(final(2, alone[0], lanes={lane}) == ({group:1}, 0), "a single lane is lost")
        require(final(2, *alone, lanes={lane}) == ({group:2}, 1), "a single repeated lane is lost")
    require(final(1, lanes=(), checks="skipped") == ({}, 0), "documentation alone needs no lane")
    weekly = [ran(group,1,scheduled=True) for group in once]
    require(final(1, *weekly, event="schedule") == (once, 0), "a scheduled run is lost")

    # A lane that ran again without leaving evidence is known by its conclusion alone.
    for result in ("failure","cancelled","skipped"):
        for job in ("checks","contracts"):
            rejects(lambda: final(2, *first, **{job:result}), "failed validation")
    rejects(lambda: final(1, *first, said=LANES-{"mac"}), "differ from plan")
    # A failure wins over an earlier success, also past nine attempts and without a receipt.
    rejects(lambda: final(2, *first, ran("mac",2,**failed)), "wrong or incomplete")
    rejects(lambda: final(10, ran("mac",9), ran("mac",10,**failed), rust, services, web), "wrong or incomplete")
    rejects(lambda: final(2, *first, {"evidence-web-2":[page]}), "missing group")
    rejects(lambda: final(1, rust, services, web), "missing group")
    # Another run, commit, base, plan or set of inputs proves nothing, in whichever attempt.
    for change, error in [({"run":"41"},"wrong run"), ({"commit":"c"*40},"wrong or incomplete"),
                          ({"base":"c"*40},"wrong run"), ({"inputs":{}},"wrong run"),
                          ({"lanes":[]},"unexpected, missing"), ({"cache":"unclassified"},"cache")]:
        for attempt in (1,2):
            rejects(lambda: final(2, ran("mac",attempt,**change), rust, services, web), error)
    rejects(lambda: final(1, *first, event="schedule"), "cache")
    # A folder holds what its name says, once, with the records beside their own receipt.
    receipt, *beside = web["evidence-web-1"]
    for artifacts, error in [
        ([{"evidence-mac-2":mac["evidence-mac-1"]}, rust, services, web], "wrong run"),
        ([{"evidence-mac-1":rust["evidence-rust-1"], "evidence-rust-1":mac["evidence-mac-1"]}, services, web], "wrong run"),
        ([ran("mac",3), rust, services, web], "unexpected evidence"),
        ([*first, {"evidence-other-1":mac["evidence-mac-1"]}], "unexpected evidence"),
        ([{"evidence-mac-1":[*mac["evidence-mac-1"], *ran("mac",1,cache="miss")["evidence-mac-1"]]}, rust, services, web],
         "duplicate lanes"),
        ([mac, rust, services, {"evidence-web-1":[receipt, *beside[:-1]]}], "incomplete artifact set"),
        ([mac, rust, services, {"evidence-web-1":[receipt, *beside, {**page, "again":1}]}], "duplicate artifact"),
        ([mac, rust, services, ran("web",1,artifacts=[digest(page)])], "unbound artifact"),
        ([{"evidence-mac-1":[*mac["evidence-mac-1"], page]}, rust, services, web], "unexpected artifact"),
        ([{"evidence-mac-1":[*mac["evidence-mac-1"], *beside]}, rust, services, {"evidence-web-1":[receipt]}], "artifact"),
    ]:
        rejects(lambda: final(2, *artifacts), error)
    pair = {"evidence-mac-1":[ran("mac",1,lanes={"mac"},cache=c)["evidence-mac-1"][0] for c in ("hit","miss")]}
    rejects(lambda: final(1, pair, lanes={"mac"}), "duplicate receipt")
    rejects(lambda: final(1, *first, spoil=lambda r: (r/"0.json").write_text("{}")), "unexpected evidence")
    rejects(lambda: final(1, *first, spoil=lambda r: (r/f"evidence-web-1/{digest(page)}.json").write_text("{}")), "hash")


def wiring():
    """The workflow hands the final check what it decides on. Review a change of either with both."""
    text = (ROOT/".github/workflows/check.yml").read_text()
    top, rest = text.split("\njobs:\n")
    jobs = dict(re.findall(r"(?ms)^  (\w+):\n(.*?)(?=^  \w+:\n|\Z)", rest))
    require("ADVISORY_ONLY:" not in rest and "BASE:" not in rest, "a job plans with another base")
    for job, wanted in {
        # Only the daily refresh of advisories may run without a lane.
        "every job":["- cron: '11 3 * * 0,2-6'", "ADVISORY_ONLY: ${{ github.event.schedule == '11 3 * * 0,2-6' }}",
                     "BASE: ${{ github.event.pull_request.base.sha || github.event.before || '' }}"],
        "checks":["fail-fast: false", "- if: always()", "path: .local/evidence/*.json",
                  "name: evidence-${{ matrix.group }}-${{ github.run_attempt }}"],
        "required":["if: always()", "needs: [contracts, checks]", "pattern: evidence-*", "path: reports",
                    "CONTRACTS: ${{ needs.contracts.result }}", "LANES: ${{ needs.contracts.outputs.selected }}",
                    "RESULT: ${{ needs.checks.result }}", "run: python3 tools/required.py"],
    }.items():
        lines = [line.strip() for line in jobs.get(job, top).splitlines()]
        require(set(wanted) <= set(lines), "the final check gets something else from "+job)
    require("merge-multiple" not in jobs["required"], "two attempts could overwrite each other")

    # The script itself, as the workflow starts it. Without a base every lane is planned.
    env = {**os.environ, "ADVISORY_ONLY":"false", "BASE":"", "CONTRACTS":"success", "LANES":json.dumps(sorted(LANES)),
           "GITHUB_SHA":"a"*40, "GITHUB_RUN_ID":"42", "GITHUB_RUN_ATTEMPT":"1", "GITHUB_EVENT_NAME":"pull_request"}
    with tempfile.TemporaryDirectory() as tmp:
        for change, error in [({"RESULT":"failure"},"failed validation"), ({"RESULT":"success"},"missing group"),
                              ({"RESULT":"skipped", "ADVISORY_ONLY":"true", "LANES":"[]"},None)]:
            done = sp.run([sys.executable, ROOT/"tools/required.py"], cwd=tmp, env={**env, **change},
                          capture_output=True, text=True)
            require(bool(done.returncode) == bool(error) and (error or "Verified []") in done.stdout+done.stderr,
                    "the script doesn't decide")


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
    attempts()
    wiring()
    bindings()
    downloads()
    compiler_reports()
    budgets()
    print(f"{2 ** len(LANES)} lane sets, rehashed command changes, byte limits and wrong count checked")
