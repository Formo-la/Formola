"""Measure a complete machine-v1 review in a disposable populated workspace.

Linux. Pass the CLI built with powers, store_perf from the matching release
fixture generator, size S/M/L and repetitions. Optionally pass a compatible
baseline CLI for one final trial in the same store. Each sample gets its own
foreground supervisor, client, grant and issue. No preexisting store is opened.
"""
import contextlib
from hashlib import sha256
import json
from pathlib import Path
import subprocess as sp
import sys
import tempfile
from time import perf_counter_ns
from uuid import uuid4

from controller import Control, exchange


def run(cli, seed, size, repetitions, baseline):
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        home = root / "data"
        env = {"FORMOLA_HOME": str(home), "XDG_RUNTIME_DIR": temporary,
               "HOME": temporary, "PATH": "/usr/bin"}

        def local(*args, data=b""):
            # Set up the older compatible layout when comparing across upgrades.
            return json.loads(sp.check_output([baseline or cli, *args], env=env,
                                              input=data, timeout=30))

        ws = local("workspace", "create", "--json", data=b'{"name":"Core"}\n')["result"]["workspace"]
        key = json.loads((home / "registry.json").read_bytes())["stores"][ws]
        metrics = json.loads(sp.check_output(
            [seed, size, home / (key + ".sqlite"), ws], env=env, timeout=3600))
        assert metrics["issues"] == {"S": 100, "M": 10000, "L": 100000}[size]
        print(json.dumps({"cli": sha256(cli.read_bytes()).hexdigest(),
                          "generator": sha256(seed.read_bytes()).hexdigest(),
                          "fixture": metrics}), flush=True)
        trials = [cli] * repetitions + ([baseline] if baseline else [])
        for index, program in enumerate(trials, start=1):
            issue = f"00000041-0000-4000-8000-{5 * index - 4:012x}"
            args = ["access", "supervise", "--mode", "machine", "--workspace", ws, "--issue",
                    issue, "--peer", "synthetic", "--fields", "title,status", "--review"]
            with contextlib.closing(Control(program, env, *args)) as control:
                control.expect(b"ALLOW")
                control.answer(b"ALLOW")
                grant = control.expect(rb"Grant ([a-f0-9-]{36}) expires").group(1).decode()
                with sp.Popen([program, "access", "--stdio"], stdin=sp.PIPE, stdout=sp.PIPE,
                              env=env) as peer:
                    control.answer(control.expect(rb"Type ([0-9a-f]{6}) to bind").group(1))

                    def request(method, params):
                        return exchange(peer, {"v": 1, "id": uuid4().hex,
                                               "method": "access." + method, "params": params})

                    hello = request("hello", {"maxMinor": 0, "required": ["access.review"]})["result"]
                    assert hello["issue"] == issue
                    op = {"op": str(uuid4()), "expected": hello["revision"]}
                    start = perf_counter_ns()
                    try:
                        answer = request("review", op)
                    except (AssertionError, json.JSONDecodeError, OSError):
                        # A missing frame after the drain interval is an unknown outcome.
                        answer = {"error":{"code":"unconfirmed"}}
                    elapsed = (perf_counter_ns() - start) // 1000
                    lines = Path(f"/proc/{control.process.pid}/status").read_text().splitlines()
                    hwm = next((int(line.split()[1]) for line in lines if line.startswith("VmHWM:")), None)
                    print(json.dumps({"sample": index, "cli":sha256(program.read_bytes()).hexdigest(),
                                      "request_us": elapsed, "supervisor_hwm_kib": hwm,
                                      "reply": answer.get("error", {}).get("code", "success")}),
                          flush=True)
                    if "result" not in answer:
                        if control.process.poll() is None:
                            control.answer(b"STOP")
                        if peer.poll() is None:
                            peer.terminate()
                        if program == baseline:
                            continue
                        raise RuntimeError("machine review could not be confirmed")
                    assert elapsed <= 5_000_000 and answer["result"]["op"] == op["op"]
                    assert request("receipt", {"op": op["op"]})["result"] == answer["result"]
                    control.answer(b"STOP")
                    assert control.process.wait(timeout=10) == peer.wait(timeout=10) == 0
                receipts = local("access", "receipts", "--workspace", ws, "--grant", grant)
                assert len(receipts) == 1 and receipts[0]["op"] == op["op"]


if __name__ == "__main__":
    n = int(sys.argv[4])
    baseline = Path(sys.argv[5]).resolve() if len(sys.argv) > 5 else None
    assert 1 <= n <= 20 - int(bool(baseline)) and sys.argv[3] in ("S", "M", "L")
    run(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), sys.argv[3], n, baseline)
