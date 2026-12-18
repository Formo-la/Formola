"""Bounded Linux stdio benchmark with discovery, denied reads and disconnect."""
import json
import math
from pathlib import Path
from resource import getrusage, RUSAGE_CHILDREN
from subprocess import Popen, PIPE
import sys
from time import perf_counter_ns

bridge = str(Path(sys.argv[1]).resolve())
cold, warm = [], []
requests = []
for repetition in range(10):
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
        cold.append(perf_counter_ns() - start)
        for i in range(20):
            start = perf_counter_ns()
            result = exchange("tools/call", {"name": "issue.read"}, i + 3)
            warm.append(perf_counter_ns() - start)
            assert result["isError"] and json.loads(result["content"][0]["text"])["code"] == "denied"
        peer.stdin.close()
        assert peer.wait(timeout=10) == 0


def summary(samples):
    samples.sort()
    return [round(samples[math.ceil(len(samples) * pct) - 1] / 1e6, 3) for pct in (.5, .95, 1)]


print(json.dumps({"launch_to_catalog_ms": summary(cold), "denied_ms": summary(warm),
                  "peak_child_kib": getrusage(RUSAGE_CHILDREN).ru_maxrss,
                  "binary_bytes": Path(bridge).stat().st_size}))
