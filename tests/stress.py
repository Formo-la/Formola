"""Bounded PERF-06 Linux probe. Use --full for M and 900 s. Emits one JSON record.
Requires the CLI and, for S/M, the store_perf example built with the same profile.
No existing registry, client credentials or provider connection are used.
"""
import argparse
from collections import Counter, deque
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import platform
import select
import shutil
import sqlite3
import subprocess as sp
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
CLOCK = time.monotonic_ns
SECOND = 1_000_000_000
CLIENTS = 8
ISSUE = "00000041-0000-4000-8000-000000000001"


class Hold(Exception):
    """The probe reached a resource stop. No successful qualification."""


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def encode(value):
    return json.dumps(value, separators=(",", ":")).encode() + b"\n"


def command(number, method, **params):
    return dict(v=2, id=f"f{number}", method=method, params=params, timeoutMs=30000)


def operation(index):
    return f"00000041-0000-4000-8009-{index:012x}"


class Trace:
    def __init__(self, home, options, report):
        self.home = home
        self.env = {"FORMOLA_HOME": str(home), "TMPDIR": str(home)}
        self.opts = options
        self.log = report
        self.processes = []
        self.start = CLOCK()
        self.next_sample = 0
        self.streak = Counter()
        self.window = deque()
        self.stats = Counter()
        self.accepted = {}
        self.path = Path(os.getenv("CARGO_TARGET_DIR", ROOT/"target")).resolve()/report["profile"]
        self.bin = self.path/"formola"
        self.seed = self.path/"examples/store_perf"
        report.update(binary_sha256=digest(self.bin), count=self.stats, samples=[], attempts=[],
                      sample_columns=["us", "disk_free", "sum_rss_kib", "max_rss_kib", "max_hwm_kib"],
                      attempt_columns=["us", "client", "method", "elapsed_us", "outcome"])

    def sample(self):
        now = CLOCK()
        if now < self.next_sample:
            return
        self.next_sample = now + SECOND//10
        free = shutil.disk_usage(self.home).free
        rss, hwm = [], [0]
        for child in self.processes:
            status = Path(f"/proc/{child.pid}/status").read_text()
            memory = {line.split()[0]: int(line.split()[1]) for line in status.splitlines()
                      if line.startswith(("VmRSS:", "VmHWM:"))}
            rss.append(memory.get("VmRSS:", 0))
            hwm.append(memory.get("VmHWM:", 0))
            self.streak[child.pid] = self.streak[child.pid] + 1 if rss[-1] > 40*1024 else 0
        self.log["peak_cli_hwm_kib"] = max(self.log.get("peak_cli_hwm_kib", 0), max(hwm))
        self.log["peak_sum_rss_kib"] = max(self.log.get("peak_sum_rss_kib", 0), sum(rss))
        self.log["lowest_disk_free"] = min(self.log.get("lowest_disk_free", free), free)
        self.log["samples"].append([(now-self.start)//1000, free, sum(rss), max(rss or [0]), max(hwm)])
        if free < 2*1024**3:
            raise Hold("less than 2 GiB disk reserve")
        if max(self.streak.values(), default=0) >= 10:
            raise Hold("helper RSS over 40 MiB for ten consecutive samples")

    def reserve(self, n):
        # Count every frame, even cancellation controls. No catch-up bursts.
        while True:
            self.sample()
            now = CLOCK()
            while self.window and now-self.window[0] >= SECOND:
                self.window.popleft()
            if len(self.window) + n <= 50:
                self.log["max_reserved_per_second"] = max(
                    self.log.get("max_reserved_per_second", 0), len(self.window) + n)
                return
            time.sleep(min(0.05, (self.window[0]+SECOND-now)/SECOND))

    def one(self, *args, body=None):
        self.reserve(1)
        self.window.append(CLOCK())
        result = sp.run([self.bin, *args, "--json"], env=self.env, capture_output=True,
                        input=encode(body) if body is not None else b"", timeout=60)
        require(result.returncode == 0 and not result.stderr, "CLI command failed")
        return json.loads(result.stdout)["result"]

    def prepare(self):
        new = self.one("workspace", "create", body={"name": "Core"})
        self.workspace, self.inc = new["workspace"], new["incarnation"]
        self.one("workspace", "select", self.workspace)
        key = json.loads((self.home/"registry.json").read_bytes())["stores"][self.workspace]
        self.db = self.home/(key+".sqlite")
        if self.opts.size == "one":
            payload = command(0, "issue.create", issue=ISSUE, incarnation=self.inc,
                              op=operation(0), fields={"title":"Core 41"})
            self.one("request", body=payload)
            fixture = dict(version=1, seed=41, issues=1,
                           fixture_sha256=hashlib.sha256(encode({**payload["params"],
                                                                "incarnation": None})).hexdigest())
        else:
            self.log["generator_sha256"] = digest(self.seed)
            with sp.Popen([self.seed, self.opts.size, self.db, self.workspace], env=self.env,
                          stdout=sp.PIPE, stderr=sp.PIPE) as proc:
                try:
                    while proc.poll() is None:
                        self.sample()
                        require(CLOCK()-self.start < 1800*SECOND, "fixture preparation timeout")
                        time.sleep(0.1)
                    require(proc.returncode == 0 and not proc.stderr.read(), "generator failed")
                    fixture = json.load(proc.stdout)
                finally:
                    if proc.poll() is None:
                        proc.kill()
            require(fixture["issues"] == {"S":100, "M":10000}[self.opts.size]
                    and fixture["seed"] == 41 and fixture["version"] == 1
                    and fixture["debug"] == self.opts.debug, "wrong seed fixture")
        self.log.update(fixture=fixture, setup_us=(CLOCK()-self.start)//1000)
        with closing(sqlite3.connect(self.db.as_uri()+"?mode=ro", uri=True)) as db:
            self.head = db.execute("SELECT head FROM metadata").fetchone()[0]
        self.row = self.one("issue", "get", ISSUE)

    def batch(self, tasks, cancel=False, lose=False, until=None):
        # One outstanding request per process, released together on a common revision.
        self.reserve(len(tasks)+int(cancel))
        if until is not None and CLOCK() >= until:
            return None
        pending, replies = {}, []
        for index, frame in tasks:
            child = self.processes[index]
            require(child.stdout not in pending, "multiple outstanding requests")
            data = encode(frame)
            if cancel:
                data += encode(command("cancel", "cancel", requestId=frame["id"]))
            start = CLOCK()
            require(child.stdin.write(data) == len(data), "short write")
            self.window.extend([CLOCK()]*(1+int(cancel)))
            pending[child.stdout] = (index, frame, start, bytearray())
        if cancel:
            # SQLite blocks acquisition until the control frame has had a chance to arrive.
            select.select(list(pending), [], [], 0.05)
            self.lock.rollback()
        while pending:
            self.sample()
            require(CLOCK()-min(entry[2] for entry in pending.values()) < 60*SECOND, "response timeout")
            for stream in select.select(list(pending), [], [], 0.05)[0]:
                index, frame, start, raw = pending[stream]
                fragment = os.read(stream.fileno(), 65536)
                require(fragment and len(raw)+len(fragment)<=262144, "broken frame")
                raw.extend(fragment)
                if b"\n" not in raw:
                    continue
                del pending[stream]
                end = CLOCK()
                require(raw.endswith(b"\n") and raw.count(b"\n")==1, "frame delimiter")
                if lose:
                    outcome = "discarded"
                else:
                    response = json.loads(raw)
                    require(response["id"]==frame["id"] and response["v"]==2 and
                            ("result" in response) != ("error" in response), "reply mismatch")
                    outcome = response.get("error", {}).get("code", "ok")
                    replies.append((frame, response))
                self.log["attempts"].append([(start-self.start)//1000, index, frame["method"],
                                             (end-start)//1000, outcome])
                self.stats[outcome] += 1
        return replies

    def edit(self, n):
        return command(n, "issue.update", issue=ISSUE, op=operation(n), incarnation=self.inc,
                       expected=self.row["revision"], patch={"title":f"Core 41 edit {n}"})

    def accept(self, frame, receipt):
        p = frame["params"]
        require(receipt["op"]==p["op"] and receipt["durability"]=="local"
                and receipt["revision"] != p["expected"] and p["op"] not in self.accepted,
                "bad receipt")
        self.accepted[p["op"]] = receipt["revision"]
        self.row = dict(title=p["patch"]["title"], revision=receipt["revision"])
        self.stats["accepted"] += 1

    def exercise(self):
        for _ in range(CLIENTS):
            self.processes.append(sp.Popen([self.bin, "serve", "--stdio"], env=self.env,
                                           stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.PIPE, bufsize=0))
        hello = [(i, command(i, "hello", workspace=self.workspace, maxMinor=0,
                              require=["issue.get", "issue.count", "issue.update", "operation.get"]))
                 for i in range(CLIENTS)]
        for _, reply in self.batch(hello):
            require(reply["result"]["incarnation"]==self.inc, "changed incarnation")
        with closing(sqlite3.connect(self.db)) as self.lock:
            self.lock.execute("BEGIN IMMEDIATE")
            _, cancelled = self.batch([(0, self.edit(10))], cancel=True)[0]
            require(cancelled["error"]["code"]=="cancelled" and
                    cancelled["error"]["outcome"]=="unchanged", "cancellation failed")
        lost = self.edit(11)
        self.batch([(1, lost)], lose=True)
        query = command(12, "operation.get", op=lost["params"]["op"])
        _, recovered = self.batch([(2, query)])[0]
        self.accept(lost, recovered["result"])
        self.stats["reconciled"] += 1
        started = CLOCK()
        self.log["start_us"] = (started-self.start)//1000
        rounds = 0
        while CLOCK()-started < self.opts.seconds*SECOND:
            tasks = []
            for i in range(CLIENTS):
                number = 100+rounds*CLIENTS+i
                if i < 3:
                    frame = self.edit(number)
                elif i < 7:
                    frame = command(number, "issue.get", issue=ISSUE)
                else:
                    frame = command(number, "issue.count", showDone=True)
                tasks.append(((i+rounds)%CLIENTS, frame))
            before = self.row
            winners, reads, busy_writers = [], [], []
            completed = self.batch(tasks, until=started+self.opts.seconds*SECOND)
            if completed is None:
                break
            for frame, reply in completed:
                if "error" in reply:
                    err = reply["error"]
                    if err["code"]=="busy" and frame["method"]=="issue.update":
                        busy_writers.append(frame)
                    require(err["outcome"]=="unchanged" and
                            (err["code"]=="busy" or
                             (err["code"]=="stale" and frame["method"]=="issue.update")),
                            "unexpected refusal")
                elif frame["method"]=="issue.update":
                    winners.append((frame, reply["result"]))
                elif frame["method"]=="issue.get":
                    reads.append(reply["result"])
                else:
                    require(reply["result"]["counts"]["total"]==self.log["fixture"]["issues"],
                            "count drift")
            require(len(winners)==1, "collision requires exactly one winner")
            self.accept(*winners[0])
            # Lock contention can refuse both other writers before comparing
            # revisions. Replay one such exact intent after the writer barrier.
            if len(busy_writers)==2:
                retry = {**busy_writers[0], "id": f"retry{rounds}"}
                _, result = self.batch([((rounds+4)%CLIENTS, retry)])[0]
                require(result["error"]["code"]=="stale" and
                        result["error"]["outcome"]=="unchanged", "busy retry was not stale")
                self.stats["stale_after_busy"] += 1
            for row in reads:
                require(row["issue"]==ISSUE and any(row["revision"]==r["revision"]
                        and row["title"]==r["title"] for r in (before,self.row)), "torn read")
            rounds += 1
            self.log.update(rounds=rounds, load_us=(CLOCK()-started)//1000)
        self.log["load_us"] = (CLOCK()-started)//1000
        require(self.stats["stale"]>0, "no stale writer")
        for child in self.processes:
            child.stdin.close()
        for child in self.processes:
            require(child.wait(timeout=10)==0 and not child.stderr.read(), "unclean close")

    def close(self):
        for child in self.processes:
            if child.poll() is None:
                child.kill()
            child.wait(timeout=5)
            child.stdin.close()
            child.stdout.close()
            child.stderr.close()
        self.processes.clear()

    def verify(self):
        # Compare every accepted write, including any hidden extra or cancelled commit,
        # with a new read-only connection and then ask an independently reopened writer.
        with closing(sqlite3.connect(self.db.as_uri()+"?mode=ro", uri=True)) as db:
            head = db.execute("SELECT head FROM metadata").fetchone()[0]
            require(head==self.head+len(self.accepted), "unexpected history length")
            stored = {}
            for op, raw in db.execute("SELECT id,payload FROM records WHERE kind='receipt' AND id GLOB ?",
                                      [operation(0)[:-12]+"*"]):
                if op != operation(0):
                    value = json.loads(raw)["value"]
                    require(value["op"]==op, "wrong operation")
                    stored[op] = value["revision"]
            require(stored==self.accepted, "receipt set mismatch")
        row = self.one("issue", "get", ISSUE)
        require(all(row[k]==self.row[k] for k in ("title","revision")), "reopen mismatch")
        require(self.one("workspace", "verify")["completed"], "verification refused")
        self.log.update(checked_receipts=len(stored), head_delta=head-self.head, reopened=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--debug", action="store_true")
    parser.add_argument("--size", choices=("one", "S"), default="one")
    parser.add_argument("--seconds", type=int, default=5)
    parser.add_argument("--full", action="store_true")
    args = parser.parse_args()
    if not sys.platform.startswith("linux") or not 1<=args.seconds<=60:
        parser.error("use Linux and a reduced duration from 1 through 60 seconds")
    if args.full:
        if len(sys.argv)!=2:
            parser.error("--full requires release M for exactly 900 seconds")
        args.size, args.seconds = "M", 900
    log = dict(version=1, clients=CLIENTS, frames_per_second_cap=50, size=args.size,
               target_seconds=args.seconds, profile="debug" if args.debug else "release",
               source=digest(Path(__file__)), kernel=platform.release(), machine=platform.machine(),
               cpu_affinity=len(os.sched_getaffinity(0)), python=platform.python_version(),
               clock="monotonic_ns", image=os.getenv("ImageVersion","unknown"),
               schema=digest(ROOT/"contracts/local/v2/schema.json"), lock=digest(ROOT/"Cargo.lock"),
               head=sp.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip())
    started = CLOCK()
    try:
        with tempfile.TemporaryDirectory() as tmp:
            trace = Trace(Path(tmp).resolve(), args, log)
            try:
                trace.prepare()
                trace.exercise()
            finally:
                trace.close()
            trace.verify()
        code = 0
    except Hold as e:
        log["hold"] = str(e)
        code = 3
    except Exception as e:
        log["failure"] = str(e) if type(e) is ValueError else type(e).__name__
        code = 1
        tip = e.__traceback__
        while tip.tb_next is not None and tip.tb_next.tb_frame.f_code.co_name != "require":
            tip = tip.tb_next
        log["line"] = tip.tb_lineno
    log.update(exit=code, total_us=(CLOCK()-started)//1000)
    data = json.dumps(log, separators=(",", ":"), sort_keys=True).encode() + b"\n"
    out = ROOT/".local/evidence"
    out.mkdir(parents=True, exist_ok=True)
    (out/(hashlib.sha256(data).hexdigest()+".json")).write_bytes(data)
    print(json.dumps({k:v for k,v in log.items() if k not in {"attempts","samples"}}, sort_keys=True))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
