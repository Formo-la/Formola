"""Run the independent Chromium capacity consumer from apps/web on Linux."""
import argparse
import json
from pathlib import Path
import statistics
import subprocess
import time

import psutil


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("input", type=Path)
    args.add_argument("size", choices=[100, 10000, 100000], type=int)
    args.add_argument("--archive", action="store_true")
    opts = args.parse_args()
    command = ["node", "test/capacity.mjs", str(opts.input.resolve()), str(opts.size)]
    if opts.archive:
        command.append("archive")
    samples = []
    with subprocess.Popen(command, stdout=subprocess.PIPE) as process:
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
    baseline = [p for a, b, _, p, _ in samples
                if result["blankStart"] <= a and b <= result["blankEnd"]]
    tree = {"columns": ["start_ms", "end_ms", "descendants", "pss_bytes", "rss_bytes"],
            "rows": samples, "exit": process.returncode, "baseline_count": len(baseline)}
    if baseline:
        blank = statistics.median(baseline)
        tree.update({"baseline": blank, "peak_delta": max(r[3] for r in samples) - blank})
    print(json.dumps({"client": result, "process_tree": tree}, separators=(",", ":")))
    if (process.returncode or not baseline or not result.get("originClosed")
            or result.get("unserved") != 0
            or [s.get("before") for s in result["samples"]] != ["none", "urgent", "high"]):
        raise SystemExit("Incomplete offline or memory evidence")


if __name__ == "__main__":
    main()
