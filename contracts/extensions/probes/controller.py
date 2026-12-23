"""End-to-end subprocess check for a trusted local CLI built with powers.

All consent events and data are synthetic and confined to one temporary profile.
"""
import contextlib
import hashlib
import json
import os
from pathlib import Path
import pty
import re
import select
import subprocess as sp
import sys
import tempfile
from time import monotonic, sleep
from uuid import uuid4

from jsonschema import Draft202012Validator


def uid():
    return str(uuid4())


class Control:
    def __init__(self, cli, env, *args, inherit=()):
        self.fd, slave = pty.openpty()
        self.process = sp.Popen([cli, *args], env=env, stdin=slave, stderr=slave,
                                stdout=sp.DEVNULL, pass_fds=inherit)
        os.close(slave)
        self.received = b""

    def expect(self, pattern):
        end = monotonic() + 30
        while monotonic() < end:
            match = re.search(pattern, self.received)
            if match:
                self.received = self.received[match.end():]
                return match
            if select.select([self.fd], [], [], 0.25)[0]:
                self.received += os.read(self.fd, 32768)
        raise TimeoutError("trusted channel unavailable")

    def answer(self, text):
        os.write(self.fd, text + b"\n")

    def close(self):
        if self.process.poll() is None:
            self.process.terminate()
            self.process.wait(timeout=10)
        os.close(self.fd)


def exchange(peer, message):
    peer.stdin.write(json.dumps(message).encode() + b"\n")
    peer.stdin.flush()
    assert select.select([peer.stdout], [], [], 15)[0]
    line = peer.stdout.readline()
    assert b"withheld" not in line
    result = json.loads(line)
    assert result["id"] == message["id"]
    return result


def idle_sample(processes, seconds):
    """Measure both ends of a quiet grant on Linux. No issue fields or process IDs."""
    def snapshot(child):
        assert child.poll() is None
        path = Path("/proc") / str(child.pid)
        stat = (path / "stat").read_text().rsplit(")", 1)[1].split()
        def field(file, name):
            return int(re.search(rf"^{name}:\s+(\d+)", file.read_text(), re.M).group(1))
        return {"cpu_ticks": int(stat[11]) + int(stat[12]),
                "voluntary_switches": sum(field(p / "status", "voluntary_ctxt_switches")
                                          for p in (path / "task").iterdir()),
                "rss_peak_kib": field(path / "status", "VmHWM"),
                "pss_kib": field(path / "smaps_rollup", "Pss")}

    settle = 60 if seconds == 600 else 1
    sleep(settle)
    first = [snapshot(child) for child in processes]
    started = monotonic()
    sleep(seconds)
    last = [snapshot(child) for child in processes]
    print(json.dumps({"settled_s": settle, "measured_s": round(monotonic() - started, 3),
                      "ticks_s": os.sysconf("SC_CLK_TCK"), "order": ["controller", "peer"],
                      "initial": first, "final": last}), flush=True)


def check(cli, root, idle=0):
    env = {"FORMOLA_HOME": str(root / "data"), "XDG_RUNTIME_DIR": str(root),
           "HOME": str(root), "PATH": "/usr/bin"}

    def run(*args, payload=None):
        data = json.dumps(payload).encode() + b"\n" if payload is not None else b""
        return json.loads(sp.run([cli, *args], input=data, check=True, env=env,
                                 timeout=30, stdout=sp.PIPE).stdout)

    inventory = run("access", "capabilities", "--json")["result"]
    assert not (root / "data").exists()
    assert inventory["machine"]["state"] == "requires_grant"
    assert inventory["remote"]["state"] == "disabled"
    tools = Path(__file__).resolve().parents[1] / "tools.json"
    assert inventory["assistant"]["toolsSha256"] == hashlib.sha256(tools.read_bytes()).hexdigest()
    workspace = run("workspace", "create", "--json", payload={"name": "Core"})["result"]
    ws = workspace["workspace"]
    issue = uid()
    run("request", "--workspace", ws, "--json", payload={
        "v": 2, "id": "a", "method": "issue.create",
        "params": {"op": uid(), "issue": issue, "incarnation": workspace["incarnation"],
                   "fields": {"title": "Synthetic", "body": "withheld"}}})

    def stored():
        return run("issue", "get", issue, "--workspace", ws, "--json")["result"]

    schemas = Path(__file__).resolve().parents[2] / "machine/v1"
    responses = Draft202012Validator(json.loads((schemas / "response.json").read_bytes()))
    target = ["--workspace", ws, "--issue", issue, "--peer", "synthetic"]
    old_grant = None
    if not idle:
        # Lose the process while listening. Only a separately approved
        # supervisor may recover its own abandoned endpoint.
        with contextlib.closing(Control(cli, env, "access", "supervise", "--mode",
                                        "machine", *target)) as abandoned:
            abandoned.expect(b"ALLOW")
            abandoned.answer(b"ALLOW")
            old_grant = abandoned.expect(rb"Grant ([a-f0-9-]{36}) expires").group(1).decode()
            abandoned.process.kill()
            assert abandoned.process.wait(timeout=10) != 0
        denied = sp.run([cli,"access","--stdio"], input=b"", stdout=sp.PIPE,
                        stderr=sp.PIPE, env=env, timeout=10)
        assert denied.returncode != 0 and not denied.stdout
    with contextlib.closing(Control(cli, env, "access", "supervise", "--mode", "machine",
                                    *target, "--fields", "title,status", "--review")) as control:
        control.expect(b"ALLOW")
        control.answer(b"ALLOW")
        grant = control.expect(rb"Grant ([a-f0-9-]{36}) expires").group(1).decode()
        assert old_grant != grant
        with sp.Popen([cli, "access", "--stdio"], stdin=sp.PIPE, stdout=sp.PIPE,
                      env=env) as peer:
            control.answer(control.expect(rb"Type ([0-9a-f]{6}) to bind").group(1))

            def request(method, params):
                response = exchange(peer, {"v": 1, "id": uuid4().hex,
                                           "method": "access." + method, "params": params})
                responses.validate(response)
                return response

            h = request("hello", {"maxMinor": 0, "required": ["access.review"]})["result"]
            assert h["issue"] == issue
            assert h["schema"] == inventory["machine"]["schema"]
            assert h["limits"] == inventory["machine"]["limits"]
            assert "access.progress" not in h["methods"]
            schema = schemas / "schema.json"
            assert h["schema"]["sha256"] == hashlib.sha256(schema.read_bytes()).hexdigest()
            assert request("read", {"issue": uid()})["error"]["code"] == "invalid"
            assert request("read", {})["result"]["title"] == "Synthetic"
            op = {"op": uid(), "expected": h["revision"]}
            move = request("review", op)["result"]
            assert request("review", op)["result"] == move
            assert request("receipt", {"op": op["op"]})["result"] == move
            assert request("receipt", {"op": uid()})["error"]["code"] == "absent"
            observed = request("observe", {"after":"0"})["result"]
            assert observed["after"] == "1" and observed["events"][0]["op"] == op["op"]
            assert request("read", {})["error"]["code"] == "stale"
            assert stored()["status"] == "review"
            if idle:
                idle_sample([control.process, peer], idle)
            start = monotonic()
            control.answer(b"STOP")
            assert control.process.wait(timeout=10) == 0
            assert peer.wait(timeout=10) == 0
            if idle:
                print(json.dumps({"stop_to_both_exited_ms": round(1000 * (monotonic() - start), 3)}))
        receipts = run("access", "receipts", "--workspace", ws, "--grant", grant)
        assert len(receipts) == 1 and receipts[0]["op"] == op["op"]
    assert stored()["revision"] == move["revision"]
    assert stored()["body"] == "withheld"
    print("temporary foreground grant and independent receipt check passed")
    if idle:
        return

    assert run("access", "receipts", "--workspace", ws, "--grant", old_grant) == []
    with contextlib.closing(Control(cli, env, "access", "supervise", "--mode",
                                    "assistant", *target)) as control:
        control.expect(b"ALLOW")
        control.answer(b"ALLOW")
        control.expect(rb"Grant ([a-f0-9-]{36}) expires")
        with sp.Popen([cli, "assistant", "--stdio"], stdin=sp.PIPE, stdout=sp.PIPE,
                      env=env) as peer:
            control.answer(control.expect(rb"Type ([0-9a-f]{6}) to bind").group(1))

            def rpc(method, params):
                return {"jsonrpc":"2.0", "id":uuid4().hex, "method":method, "params":params}

            version = inventory["assistant"]["protocol"]
            init = rpc("initialize", {"protocolVersion":version,"capabilities":{},
                                      "clientInfo":{"name":"independent","version":"1"}})
            assert exchange(peer, init)["result"]["protocolVersion"] == version
            peer.stdin.write(b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
            peer.stdin.flush()
            assert exchange(peer, rpc("tools/list", {}))["result"]["tools"] == json.loads(tools.read_bytes())
            for approved in [False, True]:
                call = rpc("tools/call", {"name":"issue.read","arguments":{}})
                peer.stdin.write(json.dumps(call).encode() + b"\n")
                peer.stdin.flush()
                challenge = control.expect(rb"Type ([0-9a-f]{6}) to allow once").group(1)
                control.answer(challenge if approved else b"deny")
                assert select.select([peer.stdout], [], [], 10)[0]
                reply = json.loads(peer.stdout.readline())["result"]
                assert reply["isError"] != approved
                row = json.loads(reply["content"][0]["text"])
                if approved:
                    assert set(row) == {"issue","key","revision","title"}
                    assert row["title"] == "Synthetic" and row["revision"] == move["revision"]
                else:
                    assert row["code"] == "denied" and "Synthetic" not in str(row)
            suggestion = {"name":"issue.propose","arguments":{"expected":row["revision"],
                          "patch":{"title":"Assistant proposal"}}}
            reply = exchange(peer, rpc("tools/call",suggestion))["result"]
            assert json.loads(reply["content"][0]["text"]) == {"outcome":"proposal_only"}
            challenge = control.expect(rb"Type APPLY ([a-f0-9-]{36})")
            assert stored()["title"] == "Synthetic"
            control.answer(b"APPLY " + challenge.group(1))
            control.expect(rb"Saved locally")
            assert stored()["title"] == "Assistant proposal" and stored()["body"] == "withheld"
            stale = exchange(peer, rpc("tools/call", {"name":"issue.read","arguments":{}}))["result"]
            assert stale["isError"] and json.loads(stale["content"][0]["text"])["code"] == "stale"
            control.answer(b"STOP")
            assert control.process.wait(timeout=10) == peer.wait(timeout=10) == 0
    print("abandoned endpoint recovery, per-read MCP review and separately approved proposal passed")

    def write(name, text):
        path = root / name
        path.write_text(text)
        path.chmod(0o600)
        return str(path)

    path = write("reviewed", """#!/usr/bin/python3
import json
print(input(), flush=True)
item = json.loads(input())["items"][0]
assert "body" not in item
print(json.dumps({"v": 1, "method": "plugin.propose", "items": [{"issue": item["issue"],
      "expected": item["revision"], "patch": {"title": "Manually approved"}}]}))
""")
    Path(path).chmod(0o700)
    digest = hashlib.sha256(Path(path).read_bytes()).hexdigest()
    install = write("installation", json.dumps({"path": path, "sha256": digest,
                    "publisher": "synthetic", "license": "MIT", "version": "1",
                    "major": 1, "operations": ["plugin.propose"]}))
    if sys.platform == "linux":
        # A foreign process may have left one inheritable descriptor open.
        # The plugin must not see it, even under an approved launch.
        marker = root / "inherited"
        with (root / "unrelated").open("w") as handle:
            binary = write("fd-check", f"""#!/usr/bin/python3
import os
assert os.path.samestat(os.fstat({handle.fileno()}), os.stat({str(root / 'unrelated')!r}))
open({str(marker)!r}, "w").close()
""")
            Path(binary).chmod(0o700)
            candidate = json.loads(Path(install).read_bytes())
            candidate["path"] = binary
            candidate["sha256"] = hashlib.sha256(Path(binary).read_bytes()).hexdigest()
            bad = write("fd-check-install", json.dumps(candidate))
            with contextlib.closing(Control(cli, env, "extension", "run", "--installation-file",
                                           bad, *target, inherit=(handle.fileno(),))) as control:
                control.expect(b"ALLOW")
                control.answer(b"ALLOW")
                assert control.process.wait(timeout=15) != 0
                assert not marker.exists(), "plugin inherited an unrelated descriptor"

    with contextlib.closing(Control(cli, env, "extension", "run", "--installation-file",
                                    install, *target)) as control:
        control.expect(b"ALLOW")
        control.answer(b"ALLOW")
        challenge = control.expect(rb"Type APPLY ([a-f0-9-]{36})")
        assert stored()["title"] == "Assistant proposal"
        control.answer(b"APPLY " + challenge.group(1))
        assert control.process.wait(timeout=15) == 0
    assert stored()["title"] == "Manually approved"
    assert stored()["body"] == "withheld"

    repo = root / "repo"
    repo.mkdir()

    def git(*args):
        return sp.check_output(["/usr/bin/git", "-c", "core.hooksPath=/dev/null",
                                "-c", "user.name=synthetic", "-c", "user.email=synthetic@example.invalid",
                                *args], env=env, cwd=repo, timeout=15)

    git("init", "-q")
    git("commit", "--allow-empty", "-m", "temporary synthetic control")
    command = write("check", """#!/usr/bin/python3
import json
import sys
item = json.loads(input())
assert item["selection"] == "with" and "title" not in item and "body" not in item
assert sys.argv[1] == item["issue"]
""")
    Path(command).chmod(0o700)
    destination = root / "tree"
    plan = write("plan", json.dumps({"executable": command,
                 "digest": hashlib.sha256(Path(command).read_bytes()).hexdigest(),
                 "args": ["{id}"], "plain": True, "repository": str(repo),
                 "base": git("rev-parse", "HEAD").decode().strip(),
                 "branch": "agent/" + stored()["key"].lower(), "destination": str(destination)}))
    with contextlib.closing(Control(cli, env, "session", "start", "--command-file",
                                    plan, *target, "--selection", "0..4")) as control:
        control.expect(b"ALLOW")
        control.answer(b"ALLOW")
        assert control.process.wait(timeout=35) == 0
    assert (destination / ".git").exists()
    print("plugin approval and separate command checkout passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as root:
        idle = int(sys.argv[2]) if len(sys.argv) > 2 else 0
        assert 0 <= idle <= 600
        check(str(Path(sys.argv[1]).resolve()), Path(root), idle)
