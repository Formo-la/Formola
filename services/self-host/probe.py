"""Exercise an isolated Linux loopback server and account for process CPU and stored rows.
Run from any directory with a built binary path as the sole argument.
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
        operate("backup", path, copy)
    original = rows(path)
    for target in (path, copy):
        with server(target) as (port, _):
            assert rows(target) == original
            assert transact(port, cases["receipt"], base)[0] == 200
            assert transact(port, cases["read"], {**base, "authorization": "Bearer " + "00" * 32})[0] == 403
    print("concurrent exact retry, mailbox, restart and isolated backup restore passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        exercise(pathlib.Path(folder))
