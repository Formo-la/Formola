"""Exercise the Swift package against real local children and adversarial peers."""
from pathlib import Path
import json
import os
import re
import select
import subprocess
import sys
import tempfile
import uuid

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from beside import together

BUILT = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug"
CLI = BUILT / "formola"
CARGO = ["cargo", "build", "--locked"]
SWIFT = ["swift", "build", "--build-tests", "--jobs", "2", "--package-path", "apps/mac"]
MAC = sys.platform == "darwin"
if MAC:
    # Elsewhere SwiftPM finds the tests through this index.
    SWIFT.append("--disable-index-store")

# Build a valid hello with the actual helper. Each test changes one property
# or waits for an in-flight control frame. No fixture has a stable identity.
PEER = r'''
import json, os, sys, time
from pathlib import Path
mode = Path(sys.argv[0]).name
if mode == "session-only":
    assert sys.argv[1:] == ["serve", "--stdio", "--device-v1"]
    os.execv(helper, [helper, *sys.argv[1:]])
error = {"code": "storage", "outcome": "unknown", "retryable": False, "recovery": "check_receipt"}
if mode == "uncertain-copy":
    print(json.dumps({"v": 2, "id": "1", "error": error}), flush=True)
    sys.exit(7)
if mode == "trailing":
    result = {k: caps[k] for k in ("workspace", "incarnation")}
    result.update(name="Other", prefix="OTH")
    print(json.dumps({"v": 2, "id": "1", "result": result}), flush=True)
    print("trailing", flush=True)
    sys.exit(0)
hello = json.loads(sys.stdin.readline())
if mode == "legacy-views":
    del caps["views"]
    caps["operations"].remove("view.list")
    caps["operations"].remove("view.put")
if mode == "unknown-views":
    caps["views"]["sha256"] = "0" * 64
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
elif mode in ("legacy-views", "unknown-views"):
    assert request["method"] == "issue.list" and request["params"] == {}
    body = {"result": {"items": [], "next": None, "counts": None, "viewSequence": "0"}}
elif mode == "eof":
    sys.exit(0)
elif mode in ("unknown-draft", "unknown-commit"):
    assert request["device"] == 1 and request["action"] == "draft"
    first = request["input"]
    assert first["action"] == "submit"
    Path(os.environ["FORMOLA_HOME"], mode + ".op").write_text(first["op"])
    if mode == "unknown-commit":
        pending = {"op": first["op"], "issue": first["issue"], "incarnation": caps["incarnation"],
                   "expected": caps["person"], "patch": {"title": "Test"}}
        draft = {"base": caps["person"], "title": "Test", "body": "", "unsaved": ["title"], "stale": [],
                 "composing": [], "notes": [], "pending": pending, "settled": False}
        result = {"generation": caps["device"], "draft": draft}
        print(json.dumps({"v": 2, "id": request["id"], "result": result}), flush=True)
        request = json.loads(sys.stdin.readline())
        assert request["action"] == "commit" and request["input"]["op"] == first["op"]
    body = {"error": error}
elif mode == "unknown-v2":
    assert request["method"] == "issue.update"
    body = {"error": error}
elif mode == "mismatched-commit":
    assert request["device"] == 1 and request["action"] == "commit"
    assert set(request["input"]) == {"issue", "incarnation", "generation", "op"}
    draft = {"base": caps["device"], "title": "Malformed", "body": "", "unsaved": [], "stale": [],
             "composing": [], "notes": [], "pending": None, "settled": True}
    body = {"result": {"op": request["input"]["op"], "revision": caps["person"],
                       "changed": ["title"], "durability": "local",
                       "draft": draft, "generation": caps["workspace"]}}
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


# Build the helper on its own, before the dependencies that only the sync worker and its server have.
subprocess.run([*CARGO, "-p", "formola-cli"], check=True, cwd=ROOT)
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
    private = ("draft", "commit", "copy-preview", "prepare-undo", "kept")
    assert not set(private).intersection(caps["operations"])
    issue = str(uuid.uuid4())
    selection = {"incarnation": caps["incarnation"], "issue": issue}
    read = {"device": 1, "action": "draft", "input": {**selection, "v": 1, "action": "read"}}
    commit = {"device": 1, "action": "commit", "input": {**selection,
              "op": str(uuid.uuid4()), "generation": str(uuid.uuid4())}}

    def packet(child, body):
        frame = {"id": uuid.uuid4().hex, **body}
        child.stdin.write(json.dumps(frame).encode() + b"\n")
        child.stdin.flush()
        assert select.select([child.stdout], [], [], 15)[0], "missing helper reply"
        result = json.loads(child.stdout.readline())
        assert result["id"] == frame["id"]
        return result

    for mode in ([], ["--device-v1"]):
        with subprocess.Popen([CLI, "serve", "--stdio", *mode], env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE) as child:
            assert packet(child, hello)["result"] == caps
            for action in private:
                local = {"v": 2, "method": action, "params": read["input"]}
                assert packet(child, local)["error"]["code"] == "unsupported"
            if mode:
                assert packet(child, read)["result"] == {"generation": None, "draft": None}
                assert packet(child, {**read, "device": 2})["error"]["code"] == "incompatible"
                assert packet(child, {**read, "v": 2})["error"]["code"] == "invalid"
                assert packet(child, {**read, "action": "request"})["error"]["code"] == "unsupported"
                forged = {**commit, "input": {**commit["input"], "patch": {}}}
                wrong = {**commit, "input": {**commit["input"], "incarnation": issue}}
                assert packet(child, forged)["error"]["code"] == "invalid"
                assert packet(child, wrong)["error"]["code"] == "stale"
                # The one-shot CLI remains usable with a live session, even for
                # an absent issue or unknown Undo operation.
                proposal = {"issue": issue, "op": str(uuid.uuid4()), "original": str(uuid.uuid4())}
                for action, body in [
                    ("draft", read["input"]),
                    ("prepare-undo", {"incarnation": caps["incarnation"], "items": [proposal]}),
                    ("copy-preview", {"issue": issue, "expected": issue, "viewSequence": "0"}),
                    ("kept", {"incarnation": caps["incarnation"]}),
                    ("kept", {"incarnation": caps["incarnation"], "discard": issue}),
                ]:
                    one = subprocess.run([CLI, action, "--workspace", workspace, "--json"], env=env,
                                         input=json.dumps(body).encode() + b"\n", capture_output=True, timeout=15)
                    standalone = json.loads(one.stdout)
                    reply = packet(child, {"device": 1, "action": action, "input": body})
                    assert {**standalone, "id": reply["id"]} == reply
            else:
                assert packet(child, read)["error"]["code"] == "denied"
                assert packet(child, commit)["error"]["code"] == "denied"
            child.stdin.close()
            assert child.wait(timeout=15) == 0
    premature = subprocess.run([CLI, "serve", "--stdio", "--device-v1"], env=env, capture_output=True,
                               input=json.dumps({"id": "1", **read}).encode() + b"\n", timeout=15)
    assert premature.returncode == 7 and json.loads(premature.stdout)["error"]["code"] == "incompatible"

    for name in ["session-only", "mismatched-commit", "unknown-draft", "unknown-commit", "unknown-v2",
                 "legacy-views", "unknown-views", "limits", "missing", "trailing", "uncertain-copy", "write-blocked", "stalled", "eof",
                 "cancel", "committed", "cursor", "replay"]:
        peer = home / name
        peer.write_text(f"#!{sys.executable} -I\ncaps = {caps!r}\nhelper = {str(CLI)!r}\n" + PEER)
        peer.chmod(0o700)
    swift = ["swift", "test", "--skip-build", "--package-path", "apps/mac"]
    env = {**os.environ, "TEST_HELPER": str(CLI), "TEST_HOME": str(home),
           "TEST_WORKSPACE": workspace, "TEST_STUB": str(stub),
           "TEST_SYNC_WORKER": str(BUILT / "formola-sync"), "TEST_SYNC_RELAY": str(BUILT / "formola-self-host")}
    options = {"env": env, "cwd": ROOT}
    subprocess.run(SWIFT, check=True, **options)
    sync = [*CARGO, "-p", "formola-sync", "-p", "formola-self-host", "--bins"]
    # Devices that sync mostly wait for each other. Each of those tests has its own home and
    # server, so several run at once. The others share the home above and the screen.
    apart = "SyncTests|SyncJourneyTests|SyncTroubleTests"
    devices = [*swift, "--parallel", "--filter", apart]
    if MAC:
        def ask(*command):
            return subprocess.check_output(command, cwd=ROOT, text=True).strip()
        platform = ask("xcrun", "--sdk", "macosx", "--show-sdk-platform-path")
        # SwiftPM lets only one command into its build folder, so this starts the bundle as it would.
        bundle = ["env", f"DYLD_FRAMEWORK_PATH={platform}/Developer/Library/Frameworks",
                  f"DYLD_LIBRARY_PATH={platform}/Developer/usr/lib", ask("xcrun", "--find", "xctest"), "-XCTest"]
        built = Path(ask(*SWIFT, "--show-bin-path"))/"FormolaProcessPackageTests.xctest"

        def beside(command, *classes):
            said = together(command, *([*bundle, tests, built] for tests in classes), timeout=900, **options)
            for tests, result in zip(classes, said[1:]):
                assert re.search(r"Executed [1-9]\d* tests?, with 0 failures", result), f"nothing ran: {tests}"
            return "|" + "|".join(classes).replace(",", "|")

        # Windows mostly wait and need only the helper, so what the other tests need is built
        # meanwhile. Then the windows of devices that sync have the screen to themselves, and the
        # journeys on one device need none.
        apart += beside(["nice", "-n", "15", *sync], "InterfaceTests.InterfaceTests")
        apart += beside(devices, "InterfaceTests.SyncInterfaceTests",
                        "ModelTests.JourneyTests,ModelTests.TypingTests,ModelTests.TypingCopiesTests")
    else:
        subprocess.run(sync, check=True, **options)
        subprocess.run(devices, check=True, **options)
    subprocess.run([*swift, "--skip", apart], check=True, **options)
