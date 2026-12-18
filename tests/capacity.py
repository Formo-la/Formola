"""Exercise real native launches, verification, recovery and headless idle on Linux."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import sqlite3
import subprocess as sp
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from runtime import BIN, SEED, run


def require(value):
    if not value:
        raise RuntimeError("capacity invariant failed")


def idle(env, workspace):
    with sp.Popen([BIN, "serve", "--stdio"], env=env, stdin=sp.PIPE, stdout=sp.PIPE) as child:
        try:
            for method, params in (("hello", {"workspace": workspace, "maxMinor": 0, "require": ["issue.list"]}),
                                   ("issue.list", {"limit": 50})):
                child.stdin.write(json.dumps(dict(v=2, method=method, id="probe"+method[:2], params=params)).encode()+b"\n")
                child.stdin.flush()
                require("result" in json.loads(child.stdout.readline()))
            root = Path("/proc") / str(child.pid)

            def sample():
                stats = (root / "stat").read_text().split()
                status = {s.split(":")[0]: int(s.split()[1]) for s in (root / "status").read_text().splitlines()
                          if s.startswith(("VmHWM:", "VmRSS:"))}
                io = dict((k.rstrip(":"), int(v)) for k, v in (s.split() for s in (root / "io").read_text().splitlines()))
                threads = list((root / "task").iterdir())
                switches = sum(int(line.split()[1]) for t in threads for line in (t / "status").read_text().splitlines()
                               if line.startswith(("voluntary_ctxt_switches:", "nonvoluntary_ctxt_switches:")))
                return dict(ticks=sum(map(int, stats[13:15])), switches=switches, disk_read=io["read_bytes"],
                            disk_write=io["write_bytes"], threads=len(threads), **status)
            time.sleep(60)
            first = sample()
            start = time.monotonic_ns()
            time.sleep(600)
            last = sample()
            require(child.poll() is None)
            return dict(settle_s=60, elapsed_ns=time.monotonic_ns()-start,
                        hz=os.sysconf("SC_CLK_TCK"), start=first, end=last)
        finally:
            child.stdin.close()
            require(child.wait(timeout=15) == 0)


def exercise(home, size, measure_idle):
    env = {"FORMOLA_HOME": str(home)}
    stats = run(home, size, 100)
    stats["generator_sha256"] = hashlib.sha256(SEED.read_bytes()).hexdigest()
    print(json.dumps(stats), flush=True)
    manifest = json.loads((home / "registry.json").read_bytes())
    workspace = manifest["default"]
    db = home / (manifest["stores"][workspace]+".sqlite")
    result = {"size": size}
    with sqlite3.connect(db) as connection:
        result["objects"] = dict(connection.execute("SELECT name,sum(pgsize) FROM dbstat GROUP BY name"))
        result["rows"] = dict(connection.execute("SELECT kind,count(*) FROM records GROUP BY kind"))
        result["layout"] = connection.execute("PRAGMA user_version").fetchone()[0]
        result["plans"] = {key: [row[-1] for row in connection.execute("EXPLAIN QUERY PLAN "+stmt)] for key, stmt in [
            ("first", "SELECT id,terms,seq FROM issues WHERE live=1 AND status='todo' ORDER BY seq DESC,id LIMIT 50"),
            ("seek", "SELECT id,terms,seq FROM issues WHERE live=1 AND status='todo' AND seq<=41 AND (seq<41 OR id>'x') ORDER BY seq DESC,id LIMIT 100"),
            ("label", "SELECT status,count(*) FROM issues INDEXED BY sqlite_autoindex_issues_1 WHERE live=1 AND id IN (SELECT issue FROM labels WHERE label='label-03') GROUP BY status"),
            ("count", "SELECT id,terms,status FROM issues INDEXED BY sqlite_autoindex_issues_1 WHERE live=1 AND id>'x' ORDER BY id"),
            ("history", "SELECT * FROM records WHERE kind='history' AND json_extract(CAST(payload AS TEXT),'$.issue')='x' ORDER BY id DESC LIMIT 100"),
        ]}
    connection.close()
    print(json.dumps(result), flush=True)

    def call(*args):
        start = time.monotonic_ns()
        result = sp.run([BIN,*args,"--json"],env=env,timeout=1800,capture_output=True)
        packet = json.loads(result.stdout)
        if result.returncode:
            print(json.dumps(dict(operation=args[1],exit=result.returncode,
                                  error=packet["error"]["code"],
                                  elapsed_us=(time.monotonic_ns()-start)//1000)),flush=True)
            raise RuntimeError("capacity command failed")
        response = packet["result"]
        return response, (time.monotonic_ns()-start)//1000

    if measure_idle:
        print(json.dumps({"idle": idle(env, workspace)}), flush=True)
    backup = home / "archive"
    old, _ = call("issue", "get", "COR-100")
    _, backup_us = call("workspace", "backup", backup)
    fresh, restore_us = call("workspace", "restore", backup)
    require(fresh["workspace"] != workspace)
    call("workspace", "select", fresh["workspace"])
    new, _ = call("issue", "get", "COR-100")
    require(all(new[k] == old[k] for k in ("key", "issue", "title", "body", "labels", "status")))
    require(new["revision"] != old["revision"])
    page, _ = call("issue", "list", "--limit", "50")
    require(page["counts"]["open"] == stats["fixture"]["issues"]*4//5)
    _, verify_us = call("workspace", "verify")
    print(json.dumps(dict(backup_bytes=backup.stat().st_size, backup_us=backup_us, restore_us=restore_us,
                          verify_us=verify_us, recovered=True,
                          peak_child_kib=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("size", choices=["S", "M", "L"])
    parser.add_argument("--idle", action="store_true")
    opts = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(tmp), opts.size, opts.idle)
