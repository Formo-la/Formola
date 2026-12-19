"""Run the independent Chromium capacity consumer from apps/web on Linux."""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

import psutil


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("input", type=Path)
    args.add_argument("size", choices=[100, 10000, 100000], type=int)
    args.add_argument("--archive", action="store_true")
    args.add_argument("--file", action="store_true", help="Use an empty transactional destination for export")
    args.add_argument("--profile", action="store_true",
                      help="Use a fresh on-disk profile and restart Chromium before each offline return")
    args.add_argument("--compare", choices=["idb", "sqlite"], help="Matched storage experiment in a disposable profile")
    args.add_argument("--sqlite-dist", type=Path, help="Pinned SQLite Wasm dist from the research package")
    opts = args.parse_args()
    if opts.compare:
        if opts.archive or opts.file:
            args.error("Comparison uses file transfers automatically")
        if opts.compare == "sqlite" and not opts.sqlite_dist:
            args.error("SQLite needs --sqlite-dist")
        opts.profile = True
    with tempfile.TemporaryDirectory() as folder:
        measure(opts, Path(folder))


def measure(opts, folder):
    command = ["node", "test/capacity.mjs", str(opts.input.resolve()), str(opts.size)]
    if opts.compare:
        command = ["node", "tools/comparison/compare.mjs", str(opts.input.resolve()), str(opts.size),
                   opts.compare, str(opts.sqlite_dist or "")]
    elif opts.archive or opts.file:
        command.append("archive")
    if opts.file and not opts.compare:
        command.append("file")
    samples = []
    env = os.environ.copy()
    env.pop("CAPACITY_TEMP_PROFILE", None)
    if opts.profile:
        env["CAPACITY_TEMP_PROFILE"] = str(folder)
    with subprocess.Popen(command, stdout=subprocess.PIPE, env=env) as process:
        root = psutil.Process(process.pid)
        # Drain stdout at exit. The harness emits just one record. Large
        # timing arrays must not block the child on a full pipe.
        while True:
            try:
                data, _ = process.communicate(timeout=0.1)
                break
            except subprocess.TimeoutExpired:
                pass
            start = time.time_ns() // 1_000_000
            pss = rss = n = 0
            try:
                for peer in root.children(recursive=True):
                    try:
                        info = peer.memory_full_info()
                        pss += info.pss
                        rss += info.rss
                        n += 1
                    except psutil.Error:
                        continue
            except psutil.Error:
                continue
            if n:
                samples.append([start, time.time_ns() // 1_000_000, n, pss, rss])
    if not data:
        raise SystemExit("Consumer exited before recording results")
    result = json.loads(data)
    if opts.profile:
        result["idb_disk_bytes"] = sum(p.stat().st_size for p in
            (folder / "Default" / "IndexedDB").rglob("*") if p.is_file())
    if opts.compare == "sqlite":
        result["opfs_disk_bytes"] = sum(p.stat().st_size for p in
            (folder / "Default" / "File System").rglob("*") if p.is_file())
    baseline = [p for a, b, _, p, _ in samples
                if result["blankStart"] <= a and b <= result["blankEnd"]]
    tree = {"columns": ["start_ms", "end_ms", "descendants", "pss_bytes", "rss_bytes"],
            "rows": samples, "exit": process.returncode, "baseline_count": len(baseline)}
    if baseline:
        blank = statistics.median(baseline)
        tree.update({"baseline": blank, "peak_delta": max(r[3] for r in samples) - blank})
    print(json.dumps({"client": result, "process_tree": tree}, separators=(",", ":")))
    if (process.returncode or not baseline or not result.get("originClosed")
            or (opts.profile and (result.get("restarts") != (
                (5 if opts.compare == "sqlite" else 4) if opts.compare and opts.size == 100 else 3)
                or not result["opfs_disk_bytes" if opts.compare == "sqlite" else "idb_disk_bytes"]))
            or (not opts.compare and result.get("unserved") != 0)
            or [s.get("before") for s in result["samples"]] != ["none", "urgent", "high"]):
        raise SystemExit("Incomplete offline or memory evidence")


if __name__ == "__main__":
    main()
