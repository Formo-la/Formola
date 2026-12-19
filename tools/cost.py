"""Compare unratified build and CI samples with Genesis. Preserve incomplete attempts."""
import argparse
from collections import Counter
from datetime import datetime
import hashlib
import json
from pathlib import Path

CLI_LIMITS = {"binary":10 << 20, "download":6 << 20, "installed":15 << 20}


# Linux reference graphs, baseline 5000037, including build dependencies.
# Review intentional changes together with the independent package boundaries.
GRAPH_LIMITS = {"core":27, "protocol":15, "store":49, "cli":55}
CLI_UNITS = 68
# cargo check builds host code for the schema hash as well as target metadata.
CHECK_REPEATS = {"block_buffer", "cfg_if", "cpufeatures", "crypto_common",
                 "digest", "hybrid_array", "sha2", "typenum"}


def compilation(messages):
    # Paths in Cargo JSON can disclose a checkout or account. Keep counts and
    # target names only. A package's build script is separate from its library.
    variants = Counter()
    rebuilt = 0
    for line in messages:
        record = json.loads(line)
        if record["reason"] == "compiler-artifact":
            rebuilt += not record["fresh"]
            target = record["target"]
            variants[record["package_id"], target["name"], tuple(target["kind"])] += 1
    return dict(artifacts=variants.total(), rebuilt=rebuilt,
                repeated_targets=sorted([name, copies] for (_, name, _), copies in variants.items()
                                        if copies > 1))


def compare(*, caches, seconds, allocated, peak, first=None):
    findings = []
    if first is not None and first > 90:
        findings.append("PERF-06 first feedback")
    if caches == {"hit"} and allocated >= 25*60:
        findings.append("PERF-06 runner time")
    for mode, limit in [("hit",480), ("miss",840), ("clean",2400)]:
        if caches == {mode} and seconds > limit:
            findings.append("PERF-06 "+mode+" path")
    if peak > 12 << 30:
        findings.append("PERF-06 runner memory")
    return findings


def build(rows):
    limits = {"clean":90, "identical":2, "private implementation":5, "fresh check":35}
    warnings = []
    for row in rows:
        if row["seconds"] > limits.get(row["case"], float("inf")):
            warnings.append("PERF-05 CLI "+row["case"])
        # Historical rows can predate compiler accounting. Preserve their times.
        if "artifacts" in row and row["case"] in {"clean", "fresh check", "identical",
                                                   "identical check", "private implementation",
                                                   "incremental check", "public protocol API and client"}:
            case = row["case"]
            allowed = CHECK_REPEATS if case.endswith("check") else set()
            if (row["artifacts"] > CLI_UNITS + len(allowed)
                    or any(name not in allowed or copies != 2 for name,copies in row["repeated_targets"])):
                warnings.append("CLI compiler units "+case)
            maximum = {"identical":0, "identical check":0, "private implementation":1,
                       "incremental check":1, "public protocol API and client":2}.get(case)
            if maximum is not None and row["rebuilt"] > maximum:
                warnings.append("CLI invalidation "+case)
        if row["sampled_tree_rss"] > 5 << 30:
            warnings.append("PERF-05 Rust memory")
    return warnings


def peak(rows):
    return max((r["sampled_tree_rss"] for r in rows), default=0)


def partial(reports):
    # Commands give lower bounds only. They exclude waiting, setup and uploads.
    times = [sum(c["seconds"] for c in d["commands"]) for d in reports]
    return dict(caches={d["cache"] for d in reports}, seconds=max(times, default=0),
                allocated=sum(times), peak=max((peak(d["commands"]) for d in reports),default=0))


def timeline(data):
    jobs = data["jobs"]
    start = min(datetime.fromisoformat(j["started_at"]) for j in jobs)
    finish = max(datetime.fromisoformat(j["completed_at"]) for j in jobs)
    durations = [(datetime.fromisoformat(j["completed_at"]) -
                  datetime.fromisoformat(j["started_at"])).total_seconds() for j in jobs]
    if any(value != j["seconds"] for value,j in zip(durations,jobs,strict=True)):
        raise ValueError("job times disagree")
    return dict(caches={j.get("cache","unknown") for j in jobs if j["name"].startswith("checks (")},
                first=next(j["seconds"] for j in jobs if j["name"]=="contracts"),
                seconds=(finish-start).total_seconds(), allocated=sum(durations),
                peak=max(peak(j.get("commands",[])) for j in jobs))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("samples",type=Path,help="Directory of content-addressed JSON samples")
    parser.add_argument("--review",action="store_true",help="Exit 1 on any provisional finding")
    args = parser.parse_args()
    count = 0
    findings = 0
    for path in sorted(args.samples.glob("*.json")):
        raw = path.read_bytes()
        if path.stem != hashlib.sha256(raw).hexdigest():
            raise ValueError("changed cost sample")
        data = json.loads(raw)
        if "jobs" in data and "id" in data:
            stats = timeline(data)
            checks = compare(**stats)
            print(data["id"], data["conclusion"], stats, checks)
        elif "results" in data and "iteration" in data:
            checks = build(data["results"])
            print(data["commit"][:8],data["iteration"],data.get("completed","historical"),checks)
        else:
            continue
        count += 1
        findings += len(checks)
    if not count:
        parser.error("no cost samples")
    print(count, "attempts,", findings, "individual provisional findings")
    if args.review and findings:
        raise SystemExit(1)
