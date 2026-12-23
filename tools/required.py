"""Check job conclusions and reproduce the complete command plan on a fresh runner."""
import hashlib
import json
import math
import os
from pathlib import Path
import re

from cost import CLI_LIMITS, CLI_UNITS, GRAPH_LIMITS, compare, partial
from lane import ROOT, inputs, placement, plan, releases


def aggregate(expected, observed):
    if set(expected) != set(observed) or any(v != "success" for v in observed.values()):
        raise ValueError("missing or failed validation")


def require(value, reason):
    if not value:
        raise ValueError(reason)


def size(value, limit, name):
    require(type(value) is int and 0 < value <= limit, f"invalid or over budget {name}")


def commands(rows, steps):
    require(len(rows) == len(steps), "incomplete command list")
    for row, step in zip(rows, steps, strict=True):
        for key, expected in {**step, "actual":step["expected"]}.items():
            require(type(row[key]) is type(expected) and row[key] == expected,
                    f"unexpected {key} in command result")
        elapsed = row["seconds"]
        require(type(elapsed) in (float, int) and math.isfinite(elapsed) and elapsed > 0,
                "invalid duration")
        for key in ("sampled_tree_rss", "sampled_link_rss", "link_samples"):
            require(type(row[key]) is int and row[key] >= 0, "invalid process sample")
        if "--message-format=json-render-diagnostics" in step["command"]:
            data = row.get("compiler", {})
            # One extra binary exercises the independent store consumer.
            size(data.get("artifacts"), CLI_UNITS + 1, "CLI compiler units")
            require(data["repeated_targets"] == [], "repeated CLI target")
            require(type(data["rebuilt"]) is int and 0 <= data["rebuilt"] <= data["artifacts"],
                    "invalid CLI invalidation count")
        if step["command"][:2] == ["npm", "ci"] and step["cwd"] != "contracts/extensions/probes":
            size(row["installed_bytes"], 1 << 30, "PERF-05 dependencies")
        if step["command"] == ["npm", "run", "build"] and step["cwd"].startswith("services/"):
            size(row["bundle_gzip"], 1 << 20, "PERF-01 Worker")


def artifact(data, commit, lock):
    if "program" in data:
        program = data["program"]
        require(data["lock"] == lock and program in {"formola", "formola-self-host"},
                "wrong package inputs")
        for field in ("sha256", "executable"):
            require(re.fullmatch("[a-f0-9]{64}", data[field]), "invalid package digest")
        if program == "formola":
            for key, limit in CLI_LIMITS.items():
                size(data[key], limit, f"PERF-01 CLI {key}")
        return program
    if "assets" in data:
        assets = data["assets"]
        require(set(assets) - {"open"} == {"client.js","worker.js","formola_web_bg.wasm","NOTICE.txt"},
                "missing or unexpected browser asset")
        for item in assets.values():
            require(item["bytes"] > 0 and re.fullmatch("[a-f0-9]{64}",item["sha256"]),
                    "invalid asset record")
            size(item["gzip"], 512 << 10, "PERF-01 browser asset")
        size(sum(a["gzip"] for a in assets.values()), 512 << 10, "PERF-01 browser route")
        size(assets["client.js"]["gzip"] + assets["worker.js"]["gzip"], 180 << 10, "PERF-01 JS")
        size(assets["formola_web_bg.wasm"]["gzip"], 280 << 10, "PERF-01 Wasm")
        return "web-document" if "open" in assets else "web"
    if "attempts" in data:
        require(data["head"] == commit and data["lock"] == lock and data["exit"] == 0
                and data["reopened"] is True and data["attempts"] and data["clients"] == 8
                and data["head_delta"] == data["checked_receipts"] == data["count"]["accepted"] > 0
                and all(data["count"][k] > 0 for k in ("stale","cancelled","reconciled"))
                and data["max_reserved_per_second"] <= 50, "incomplete stress")
        seconds, profile = (900,"release") if data["size"] == "M" else (5,"debug")
        require(data["target_seconds"] == seconds and data["load_us"] >= seconds*1_000_000
                and data["profile"] == profile, "short stress")
        return "stress-"+data["size"]
    if "warm_launch_us" in data:
        require(data["fixture"]["issues"] == 100 and len(data["warm_launch_us"]) == 100,
                "incomplete launch series")
        return "runtime"
    require(data.keys() == GRAPH_LIMITS.keys(), "unknown evidence")
    for package, cap in GRAPH_LIMITS.items():
        pairs = data[package]
        size(len(pairs), cap, package+" dependency graph")
        unique = sorted({(name,version) for name,version in pairs})
        require(pairs == [list(pair) for pair in unique] and
                any(name == "formola-"+package for name,_ in unique), "invalid graph")
    return "graph"


def newest(folder, groups, attempt):
    """Find each group's latest attempt and the folder with its evidence.

    A run keeps its commit, base and plan. Repeating one lane therefore keeps what the others
    proved before. Once a group ran again, its earlier evidence is stale and isn't even read."""
    found = {p.name: p for p in folder.glob("*")}
    if found and all(p.is_file() for p in found.values()):
        # GitHub unpacks a single artifact without the folder of its name. Only its receipt tells.
        receipts = [d for d in (json.loads(p.read_bytes()) for p in found.values()) if "lanes" in d]
        require(len(receipts) == 1, "missing or duplicate receipt")
        found = {"evidence-{group}-{attempt}".format_map(receipts[0]): folder}
    latest = {}
    for name, place in found.items():
        match = re.fullmatch("evidence-([a-z]+)-([1-9][0-9]*)", name)
        require(match and match[1] in groups and int(match[2]) <= int(attempt), "unexpected evidence")
        latest[match[1]] = max(latest.get(match[1], (0, None)), (int(match[2]), place))
    return latest


def verify(folder, expected, commit, *, run=None, attempt=None, base="", scheduled=False):
    from check import unique
    groups = {k:v for k,v in placement(expected).items() if v}
    require(set().union(*groups.values()) == set(expected), "uncovered lane")
    products = releases(expected, scheduled=scheduled)
    digests = inputs()
    seen = set()
    reports = []
    artifacts = {group:{} for group in groups}
    # Archived v1 receipts predate command plans. Accept only the reviewed originals.
    archive = folder.resolve() == ROOT/"docs/systems/runs" and run is None
    if archive:
        index = (folder/"SHA256SUMS").read_bytes()
        require(hashlib.sha256(index).hexdigest() ==
                "2143cc86d34bf767be9330add99987e21173c50630739bff0123cd3fcbe34a24",
                "unreviewed archived evidence")
    latest = {None: (None, folder)} if archive else newest(folder, groups, attempt)
    files = [(group, tried, path) for group, (tried, place) in latest.items() for path in place.rglob("*.json")]
    for owner, tried, path in files:
        raw = path.read_bytes()
        require(hashlib.sha256(raw).hexdigest() == path.stem, "invalid evidence hash")
        data = json.loads(raw, object_pairs_hook=unique)
        if archive:
            require(path.name.encode() in index, "unexpected archived evidence")
        if "lanes" not in data:
            if not archive:
                kind = artifact(data, commit, digests["Cargo.lock"])
                require(kind not in artifacts[owner], "duplicate artifact")
                artifacts[owner][kind] = path.stem
            continue
        group = data["group"]
        require(group in groups and group not in seen and data["lanes"] == sorted(groups[group]),
                "unexpected, missing or duplicate lanes")
        seen.add(group)
        require(data["commit"] == commit and data["completed"] is True and data["commands"],
                "wrong or incomplete evidence")
        if archive:
            require(all(r["expected"] == r["actual"] for r in data["commands"]), "failed command")
            continue
        require((group,data["run"],data["attempt"],data["base"]) == (owner,run,str(tried),base)
                and data["inputs"] == digests, "wrong run or inputs")
        require(data["cache"] in ({"clean"} if scheduled else {"hit","partial","miss"}),
                "invalid cache classification")
        steps = plan(group, groups[group], products=products[group], scheduled=scheduled)
        commands(data["commands"], steps)
        reports.append(data)
    require(seen == set(groups), "missing group")
    for report in reports:
        lanes = report["lanes"]
        beside = artifacts[report["group"]]
        programs = {"cli":"formola", "self-host":"formola-self-host"}
        required = {programs[p] for p in products[report["group"]]}
        if "native" in lanes:
            required.update(("graph", "stress-one"))
            if scheduled:
                required.update(("runtime", "stress-M"))
        if "web" in lanes:
            required.update(("web", "web-document"))
        require(required <= beside.keys(), "incomplete artifact set")
        require(report["artifacts"] == sorted(beside.pop(k) for k in required), "unbound artifact")
        require(not beside, "unexpected artifact")
    if reports and run == os.getenv("GITHUB_RUN_ID") and run is not None:
        stats = partial(reports)
        print("Command-only lower bounds in seconds and sampled tree RSS in bytes", stats)
        for warning in compare(**stats):
            print("::warning::Review provisional "+warning)
    return {group: tried for group, (tried, _) in latest.items()}


def decide(env, expected, folder):
    """The one result that allows a merge."""
    require(json.loads(env["LANES"]) == sorted(expected), "affected jobs differ from plan")
    # A repeated lane can end without evidence. Only its conclusion tells then, and GitHub
    # carries that into every later attempt.
    aggregate({"contracts", "checks"}, {
        "contracts": env["CONTRACTS"],
        "checks": "success" if not expected and env["RESULT"] == "skipped" else env["RESULT"],
    })
    attempts = verify(folder, expected, env["GITHUB_SHA"], run=env["GITHUB_RUN_ID"],
                      attempt=env["GITHUB_RUN_ATTEMPT"], base=env["BASE"],
                      scheduled=env["GITHUB_EVENT_NAME"] == "schedule")
    print("Verified", sorted(expected), "by attempt", attempts)
    # If one of these failed before, that failure still needs an owner.
    for group, tried in sorted(attempts.items()):
        if tried > 1:
            print(f"::notice::{group} counts from attempt {tried}")
    return attempts


if __name__ == "__main__":
    from selection import choose
    env = os.environ
    decide(env, set() if env["ADVISORY_ONLY"] == "true" else choose(env["BASE"]), Path("reports"))
