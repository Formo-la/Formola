#!/usr/bin/python3
"""Run inside the offline namespace only. No models, tools or grants."""
import json
from pathlib import Path
import re
import subprocess
import sys
import time

timeline = Path("/tmp/launch")
log = Path("/home/test/.local/share/opencode/log/opencode.log")


def control():
    """A working single-tool server independent of Formola and its transport."""
    with timeline.open("a") as out:
        print("started", time.monotonic(), file=out, flush=True)
        for line in sys.stdin.buffer:
            packet = json.loads(line)
            method = packet["method"]
            if method == "initialize":
                result = {"protocolVersion": "2025-11-25", "capabilities": {"tools": {}},
                          "serverInfo": {"name": "control", "version": "1"}}
            elif method == "notifications/initialized":
                continue
            elif method == "tools/list":
                print("listed", time.monotonic(), file=out, flush=True)
                result = {"tools": [{"name": "check", "inputSchema": {
                    "type": "object", "properties": {}, "additionalProperties": False}}]}
            else:
                raise ValueError("unexpected operation")
            print(json.dumps({"id": packet["id"], "jsonrpc": "2.0", "result": result}), flush=True)


def probe(label):
    start = time.monotonic()
    samples = {}
    connected = False
    expected = 1 if label == "control" else 2

    def listing(key, *args):
        result = subprocess.run(["opencode", "mcp", "list", *args], check=True,
                                capture_output=True, timeout=60)
        text = result.stdout + result.stderr
        ready = bool(re.search(rb"\bformola\s+connected\b", text))
        samples[key] = {"ms": round((time.monotonic() - start) * 1000),
                        "ready": ready, "empty": b"No MCP servers configured" in text}
        return ready

    private = listing("standalone", "--standalone")
    cold = listing("initial")
    # A delayed shared connection is diagnostic only. A shared process
    # cannot substitute for the approved dedicated session.
    end = time.monotonic() + 60
    while time.monotonic() < end:
        if log.exists() and f'message="mcp connected" server=formola tools={expected} ' in log.read_text():
            connected = True
            break
        time.sleep(0.2)
    delayed = listing("delayed")
    if timeline.exists():
        for line in timeline.read_text().splitlines():
            key, when = line.split()
            samples[key + "_ms"] = round((float(when) - start) * 1000)
    print(json.dumps({"profile": label, **samples, "verified_catalog": connected}), flush=True)
    return 0 if private and cold and delayed and connected else 42


if __name__ == "__main__":
    if sys.argv[1:] == ["assistant", "--stdio"]:
        control()
    elif sys.argv[1:] in (["control"], ["bridge"]):
        sys.exit(probe(sys.argv[1]))
    else:
        sys.exit(2)
