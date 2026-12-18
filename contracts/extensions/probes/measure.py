"""Warm MCP discovery, denied reads and shutdown on Linux.

Pass one CLI or a baseline and a candidate to interleave. Reuse the OS page
cache. There is no grant, writable profile, network access or model invocation.
"""
import hashlib
import json
import math
from pathlib import Path
from resource import getrusage, RUSAGE_CHILDREN
from statistics import median
from subprocess import Popen, PIPE
import sys
from time import perf_counter_ns


def trial(bridge):
    usage = getrusage(RUSAGE_CHILDREN)
    start = perf_counter_ns()
    with Popen([bridge, "assistant", "--stdio"], stdin=PIPE, stdout=PIPE,
               env={"HOME": "/nonexistent", "XDG_RUNTIME_DIR": "/nonexistent"}) as peer:
        def exchange(method, params, number=None):
            data = {"jsonrpc": "2.0", "method": method, "params": params}
            if number is not None:
                data["id"] = number
            peer.stdin.write(json.dumps(data).encode() + b"\n")
            peer.stdin.flush()
            if number is not None:
                msg = json.loads(peer.stdout.readline())
                assert msg["id"] == number
                return msg["result"]

        assert exchange("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                       "clientInfo": {"name": "isolated", "version": "1"}}, 1)
        exchange("notifications/initialized", {})
        assert len(exchange("tools/list", {}, 2)["tools"]) == 2
        launch = perf_counter_ns() - start
        denied = []
        for i in range(12):
            start = perf_counter_ns()
            result = exchange("tools/call", {"name": "issue.read"}, i + 3)
            elapsed = perf_counter_ns() - start
            assert result["isError"] and json.loads(result["content"][0]["text"])["code"] == "denied"
            if i >= 10:
                denied.append(elapsed)
        status = Path(f"/proc/{peer.pid}/status").read_text().splitlines()
        peak = next(int(s.split()[1]) for s in status if s.startswith("VmHWM:"))
        start = perf_counter_ns()
        peer.stdin.close()
        assert peer.wait(timeout=10) == 0
        shutdown = perf_counter_ns() - start
    final = getrusage(RUSAGE_CHILDREN)
    cpu = final.ru_utime - usage.ru_utime + final.ru_stime - usage.ru_stime
    return {"launch_ns": launch, "denied_ns": denied, "shutdown_ns": shutdown,
            "cpu_us": round(cpu * 1e6), "peak_kib": peak}


def summary(samples):
    values = sorted(samples)
    return [median(values), values[math.ceil(len(values) * .95) - 1], values[-1]]


if __name__ == "__main__":
    assert 1 <= len(sys.argv[1:]) <= 2
    paths = [Path(p).resolve() for p in sys.argv[1:]]
    trials = [[] for _ in paths]
    for path in paths:
        trial(path)
    for n in range(100):
        for i in range(len(paths))[::1 if n % 2 == 0 else -1]:
            trials[i].append(trial(paths[i]))
    for path, rows in zip(paths, trials):
        summaries = {}
        for key in rows[0]:
            samples = [r[key] for r in rows]
            if key == "denied_ns":
                samples = [s for pair in samples for s in pair]
            summaries[key] = summary(samples)
        print(json.dumps({"median_p95_max": summaries, "samples": rows,
                          "binary_bytes": path.stat().st_size,
                          "binary_sha256": hashlib.sha256(path.read_bytes()).hexdigest()}))
