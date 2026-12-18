"""Compare unratified build and CI samples with Genesis. Preserve incomplete attempts."""
import argparse
from datetime import datetime
import hashlib
import json
from pathlib import Path

CLI_LIMITS = {"binary":10 << 20, "download":6 << 20, "installed":15 << 20}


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
