"""Exercise an isolated Linux loopback server and account for process CPU and stored rows.
Run with a built binary path. Add --sample for a separate warm resource probe.
"""
import concurrent.futures
import http.client
import json
import pathlib
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager

binary = str(pathlib.Path(sys.argv[1]).resolve(strict=True))
fixtures = pathlib.Path(__file__).resolve().parents[2] / "contracts/hosted"
vectors = json.loads((fixtures / "relay.json").read_text())
mailbox = json.loads((fixtures / "mailbox.json").read_text())
workspace = vectors["cases"]["activate"]["header"]["handle"]
bearer = mailbox["bearer"]["owner"]
base = {"content-type": "application/octet-stream", "authorization": "Bearer " + bearer}


def operate(kind, path, arg):
    return subprocess.check_output([binary, kind, path, arg], text=True).strip()


@contextmanager
def server(path):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    child = subprocess.Popen([binary, "serve", path, f"127.0.0.1:{port}"])
    try:
        for _ in range(200):
            if child.poll() is not None:
                raise RuntimeError("startup failed")
            try:
                with socket.create_connection(("127.0.0.1", port), 0.1):
                    break
            except OSError:
                time.sleep(0.025)
        yield port, child.pid
    finally:
        child.terminate()
        child.wait(timeout=5)


def cpu(pid):
    total = 0
    for path in pathlib.Path(f"/proc/{pid}/task").glob("*/schedstat"):
        try:
            total += int(path.read_text().split()[0])
        except FileNotFoundError:
            pass
    return total


def transact(port, case, headers):
    conn = http.client.HTTPConnection("127.0.0.1", port=port, timeout=15)
    try:
        conn.request("POST", case["route"], bytes.fromhex(case["hex"]), headers)
        response = conn.getresponse()
        assert response.getheader("cache-control") == "no-store"
        return response.status, response.read()
    finally:
        conn.close()


def rows(path):
    with sqlite3.connect(path) as db:
        return db.execute("SELECT count(*),sum(length(value)) FROM records").fetchone()


def body(raw):
    return raw[4 + int.from_bytes(raw[:4], "big"):]


def exercise(folder):
    path, copy = folder / "test.db", folder / "backup.db"
    ticket = operate("ticket", path, workspace)
    cases = vectors["cases"]
    print("operation,status,request_bytes,response_bytes,stored_rows,stored_value_bytes,server_cpu_us,roundtrip_us")
    with server(path) as (port, pid):
        for name, case in cases.items():
            headers = {**base, "x-formola-ticket": ticket} if name == "activate" else base
            start, used = time.monotonic_ns(), cpu(pid)
            status, raw = transact(port, case, headers)
            runtime, wall = cpu(pid) - used, time.monotonic_ns() - start
            assert status == vectors["expected"][name], (name, status)
            print(name, status, len(case["hex"]) // 2, len(raw), *rows(path), runtime // 1000, wall // 1000, sep=",")
        assert body(transact(port, cases["read"], base)[1]) == body(bytes.fromhex(cases["append"]["hex"]))
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            jobs = [pool.submit(transact, port, cases["append"], base) for _ in range(4)]
        assert len(set(job.result() for job in jobs)) == 1 and jobs[0].result()[0] == 200
        for case in mailbox["requests"]:
            actor = mailbox["bearer"][case["actor"]]
            headers = {**base, "authorization": "Bearer " + actor}
            op = case["route"].split("/")[-1]
            if op in ("invite", "pair"):
                headers["x-formola-ticket"] = mailbox["ticket"]
            status, raw = transact(port, case, headers)
            assert status == 200, (op, status)
            if op == "receive":
                assert body(raw) == bytes.fromhex(["aabbcc", "7e45"][case["header"]["index"]])
        assert transact(port, mailbox["requests"][3], base)[0] == 403
        # A typed code finds the mailbox it opened. Any other code finds nothing.
        typed, peer = mailbox["typed"], {**base, "authorization": "Bearer " + mailbox["bearer"]["peer"]}
        assert transact(port, mailbox["requests"][0], {**base, "x-formola-ticket": mailbox["ticket"]})[0] == 200
        assert transact(port, typed, {**peer, "x-formola-ticket": "00" * 32})[0] == 403
        status, raw = transact(port, typed, {**peer, "x-formola-ticket": mailbox["ticket"]})
        assert status == 200 and json.loads(raw[4:])["handle"] == typed["found"] == workspace
        # Distinct batches starting at one head must not both commit.
        append = cases["append"]
        def competitor(frame_id):
            header = json.loads(json.dumps(append["header"]))
            header["head"] = len(header["frames"])
            header["prev"] = header["frames"][-1]["digest"]
            header["frames"][0]["id"] = frame_id
            meta = json.dumps(header).encode()
            data = len(meta).to_bytes(4, "big") + meta + body(bytes.fromhex(append["hex"]))
            return transact(port, {"route": append["route"], "hex": data.hex()}, base)[0]

        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            assert sorted(pool.map(competitor, ["aa" * 16, "bb" * 16])) == [200, 409]
        operate("backup", path, copy)
    original = rows(path)
    for target in (path, copy):
        with server(target) as (port, _):
            assert rows(target) == original
            assert transact(port, cases["receipt"], base)[0] == 200
            assert transact(port, cases["read"], {**base, "authorization": "Bearer " + "00" * 32})[0] == 403
    print("concurrent exact retry, mailbox, restart and isolated backup restore passed")


def sample(folder):
    path = folder / "test.db"
    ticket = operate("ticket", path, workspace)
    cases = vectors["cases"]
    with server(path) as (port, pid):
        for name in ("activate", "stage", "publish", "append"):
            headers = {**base, "x-formola-ticket": ticket} if name == "activate" else base
            assert transact(port, cases[name], headers)[0] == 200
        used, wall = cpu(pid), []
        for _ in range(20):
            for op in ("receipt", "read"):
                start = time.monotonic_ns()
                status, response = transact(port, cases[op], base)
                wall.append((time.monotonic_ns() - start) // 1000)
                assert status == 200
                if op == "read":
                    assert body(response) == body(bytes.fromhex(cases["append"]["hex"]))
        total = cpu(pid) - used
        memory = {line.split(":")[0]: int(line.split()[1])
                  for line in pathlib.Path(f"/proc/{pid}/status").read_text().splitlines()
                  if line.startswith(("VmRSS:", "VmHWM:"))}
        idle = cpu(pid)
        time.sleep(1)
        print(json.dumps(dict(elapsed_us=wall, cpu_us=total // 1000,
                              idle_us=(cpu(pid)-idle)//1000, kib=memory,
                              sqlite_bytes=sum(f.stat().st_size for f in folder.glob("test.db*")))))


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions disabled")
    with tempfile.TemporaryDirectory() as folder:
        if sys.argv[2:] == ["--sample"]:
            sample(pathlib.Path(folder))
        else:
            exercise(pathlib.Path(folder))
