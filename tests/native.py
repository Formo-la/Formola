"""Exercise the Swift package against real local children and adversarial peers."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CLI = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/formola"

# Build a valid hello with the actual helper. Each test changes one property
# or waits for an in-flight control frame. No fixture has a stable identity.
PEER = r'''
import json, os, sys, time
from pathlib import Path
mode = Path(sys.argv[0]).name
if mode == "uncertain-copy":
    error = {"code": "storage", "outcome": "unknown", "retryable": False, "recovery": "check_receipt"}
    print(json.dumps({"v": 2, "id": "1", "error": error}), flush=True)
    sys.exit(7)
if mode == "trailing":
    result = {k: caps[k] for k in ("workspace", "incarnation")}
    result.update(name="Other", prefix="OTH")
    print(json.dumps({"v": 2, "id": "1", "result": result}), flush=True)
    print("trailing", flush=True)
    sys.exit(0)
hello = json.loads(sys.stdin.readline())
if mode == "limits":
    caps["limits"]["frameBytes"] += 1
if mode == "missing":
    caps["operations"].remove("cancel")
print(json.dumps({"v": 2, "id": hello["id"], "result": caps}), flush=True)
if mode == "write-blocked":
    sys.stdin.buffer.read(1)
else:
    request = json.loads(sys.stdin.readline())
if mode in ("write-blocked", "stalled", "cancel", "committed"):
    Path(os.environ["FORMOLA_HOME"], mode + ".ready").touch()
if mode in ("write-blocked", "stalled"):
    time.sleep(30)
elif mode == "eof":
    sys.exit(0)
elif mode == "replay":
    item = {"sequence": "1", "ordinal": "0", "actor": caps["person"], "op": caps["device"],
            "target": caps["workspace"], "revision": caps["incarnation"]}
    for cursor in ["a", "b"]:
        page = {"items": [item], "next": cursor, "cursor": cursor, "viewSequence": "1"}
        print(json.dumps({"v": 2, "id": request["id"], "result": page}), flush=True)
        if cursor == "a":
            request = json.loads(sys.stdin.readline())
    sys.exit(0)
elif mode == "cursor":
    body = {"result": {"next": "different", "cursor": "a", "items": [], "viewSequence": "1"}}
else:
    control = json.loads(sys.stdin.readline())
    assert control["method"] == "cancel" and control["v"] == 2
    assert control["params"] == {"requestId": request["id"]}
    assert len({hello["id"], request["id"], control["id"]}) == 3
    if mode == "committed":
        body = {"result": {"op": request["params"]["op"], "revision": caps["person"],
                           "changed": ["title"], "durability": "local"}}
    else:
        body = {"error": {"code": "cancelled", "outcome": "unchanged",
                          "retryable": False, "recovery": "check_status"}}
print(json.dumps({"v": 2, "id": request["id"], **body}), flush=True)
'''


with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp).resolve()
    stub = home / "wrong-major"
    stub.write_text("#!/bin/sh\nread -r frame\nprintf '%s\\n' '{\"v\":1,\"id\":\"wrong\",\"result\":{}}'\n")
    stub.chmod(0o700)
    env = {"FORMOLA_HOME": str(home)}
    data = subprocess.check_output([CLI, "workspace", "create", "--json"],
                                   input=b'{"name":"Core"}\n', env=env, timeout=15)
    workspace = json.loads(data)["result"]["workspace"]
    hello = {"v": 2, "id": "1", "method": "hello",
             "params": {"workspace": workspace, "maxMinor": 0, "require": []}}
    data = subprocess.check_output([CLI, "serve", "--stdio"], env=env,
                                   input=json.dumps(hello).encode() + b"\n", timeout=15)
    caps = json.loads(data)["result"]
    for name in ["limits", "missing", "trailing", "uncertain-copy", "write-blocked", "stalled", "eof",
                 "cancel", "committed", "cursor", "replay"]:
        peer = home / name
        peer.write_text(f"#!{sys.executable} -I\ncaps = {caps!r}\n" + PEER)
        peer.chmod(0o700)
    subprocess.run(["swift", "test", "--jobs", "2", "--package-path", "apps/mac"],
                   env={**os.environ, "TEST_HELPER": str(CLI), "TEST_HOME": str(home),
                        "TEST_WORKSPACE": workspace, "TEST_STUB": str(stub)}, check=True, cwd=ROOT)
