"""Independent v2 consumer and headless integration milestone. Only temporary data."""
import base64
import hashlib
import json
import os
import sqlite3
import time
from pathlib import Path
import subprocess
import sys
import tempfile
import uuid
from concurrent.futures import ThreadPoolExecutor

ROOT = Path(__file__).resolve().parents[1]
PROFILE = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / os.environ.get("PROFILE", "debug")
BIN = PROFILE / "formola"
CLIENT = PROFILE / "examples/independent"
CASES = json.loads((ROOT / "contracts/local/v2/vectors.json").read_text())
DIGEST = hashlib.sha256((ROOT / "contracts/local/v2/schema.json").read_bytes()).hexdigest()


def uid():
    return str(uuid.uuid4())


def encode(v):
    return json.dumps(v, ensure_ascii=False, separators=(",", ":")).encode() + b"\n"


def run(*args, body=None, code=0):
    result = subprocess.run([BIN, *args, "--json"], input=b"" if body is None else encode(body),
                            capture_output=True, timeout=30)
    assert result.returncode == code, (args, result.returncode, result.stdout[:300], result.stderr[:100])
    assert not result.stderr and len(result.stdout.splitlines()) == 1
    value = json.loads(result.stdout)
    assert value["v"] == 2 and ("error" in value) == bool(code)
    if body and "id" in body and args[:2] != ("view","put"):
        assert value["id"] == body["id"]
    elif args[:2] == ("view","put"):
        assert value["id"] != body["id"]
    return value["error" if code else "result"]


def packet(method, **p):
    return {"id": uuid.uuid4().hex, "v": 2, "method": method, "params": p}


def request(method, code=0, **params):
    return run("request", body=packet(method, **params), code=code)


def pipe():
    return subprocess.Popen([BIN, "serve", "--stdio"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE)


def exchange(child, method, **params):
    sent = packet(method, **params)
    child.stdin.write(encode(sent))
    child.stdin.flush()
    response = json.loads(child.stdout.readline())
    assert response["id"] == sent["id"], response
    return response


def evaluation(home):
    before = (home / "registry.json").read_bytes()
    target = home / "selected.jsonl"
    gh = dict(number=1, title="Selected Ω", body="Text\r\nLine two", state="OPEN",
              stateReason=None, url="https://github.com/example/synthetic/issues/1")
    linear = dict(identifier="DEV-2", title="Second", description=None,
                  state={"type": "started"}, url="https://linear.app/fixture/issue/DEV-2")
    closed = dict(gh, number=2, title="Deferred", state="CLOSED", stateReason="NOT_PLANNED",
                  url="https://github.com/example/synthetic/issues/2")
    cmd = ("workspace", "evaluate", "github")
    review = run(*cmd, body={"issues": [gh, closed]})
    assert not review["archived"] and review["statuses"] == {"todo": 1, "canceled": 1}
    assert "Selected" not in str(review) and gh["url"] not in str(review)
    args = (*cmd, "--confirm", review["review"], "--archive", target)
    for data in ({"issues": []}, {"issues": [gh, gh]}, {"issues": [gh, linear]},
                 {"issues": [dict(gh, body="x" * 8192)]}, {"issues": [dict(gh, owner="untrusted")]},
                 {"issues": [dict(closed, stateReason=None)]}, {"issues": [dict(gh, url=gh["url"]+"?q")]},
                 {"issues": [gh, dict(closed, url=closed["url"].replace("/example/", "/other/"))]},
                 {"issues": [gh] * 101}, {"issues": [dict(gh, body="x" * 2097152)]}):
        bad = subprocess.run([BIN, *cmd, "--json"], input=encode(data), capture_output=True, timeout=10)
        assert bad.returncode and not bad.stderr and b"Selected" not in bad.stdout
    for raw in (b'{"issues":[],"issues":[]}', b'{"issues":['):
        assert subprocess.run([BIN, *cmd, "--json"], input=raw, capture_output=True, timeout=5).returncode
    def refuse(*args, rows):
        result = subprocess.run([BIN, *args, "--json"], input=encode({"issues": rows}),
                                capture_output=True, timeout=10)
        assert result.returncode and not result.stderr and "error" in json.loads(result.stdout)
    refuse(*args, rows=[gh])
    refuse(*args, rows=[gh, dict(closed, body="changed")])
    refuse("--workspace", uid(), *args, rows=[gh, closed])
    assert not target.exists()
    assert run(*args, body={"issues": [gh, closed]})["archived"]
    if os.name == "posix":
        assert target.stat().st_mode & 0o077 == 0
    saved = target.read_bytes()
    refuse(*args, rows=[gh, closed])
    assert saved == target.read_bytes()
    second = home / "second.jsonl"
    cmd = ("workspace", "evaluate", "linear")
    review = run(*cmd, body={"issues": [linear]})
    assert review["statuses"] == {"progress": 1}
    refuse(*cmd, rows=[dict(linear, state={"type": "unrecognized"})])
    run(*cmd, "--confirm", review["review"], "--archive", second, body={"issues": [linear]})
    assert (home / "registry.json").read_bytes() == before
    for archive, expected in [(target, gh), (second, linear)]:
        new = run("workspace", "import-archive", archive)
        prefix = ("--workspace", new["workspace"])
        assert run(*prefix, "workspace", "verify")["completed"]
        rows = run(*prefix, "issue", "list")["items"]
        assert len(rows) == 1 and rows[0]["title"] == expected["title"]
        row = run(*prefix, "issue", "get", rows[0]["issue"])
        assert row["body"] == "Source — " + expected["url"] + "\n\n" + ("Text\nLine two" if expected is gh else "")
        assert row["assignee"] is None
    print("Selected GitHub and Linear files, review binding, refusals and native restore passed")


def test(home):
    if os.name == "posix":
        lock = home / "setup.lock"
        lock.symlink_to(home / "unintended")
        refused = subprocess.run([BIN, "workspace","create","--json"], input=encode(CASES["setup"]),
                                 capture_output=True, timeout=10)
        assert refused.returncode and not (home / "unintended").exists()
        lock.unlink()
    w = run("workspace", "create", body=CASES["setup"])["workspace"]
    assert run("workspace", "list")["items"][0]["workspace"] == w
    run("workspace", "select", w)
    caps = run("capabilities")
    assert caps["workspace"] == w and caps["schema"]["sha256"] == DIGEST
    assert {"issue.update", "issue.create", "operation.get"}.issubset(caps["operations"])
    inc = caps["incarnation"]
    issue, op = uid(), uid()
    create = dict(incarnation=inc, op=op, issue=issue, fields={"title": "One offline issue"})
    # Interruption after actual commit with no decoded client receipt.
    proc = subprocess.Popen([BIN, "request", "--json"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    proc.stdin.write(encode(packet("issue.create", **create)))
    proc.stdin.close()
    assert proc.wait(timeout=30) == 0
    proc.stdout.close()
    receipt = request("operation.get", op=op)
    row = request("issue.create", **create)
    assert row["key"] == "COR-1" and row["revision"] == receipt["revision"]
    assert request("issue.create", 4, **{**create, "fields": {"title": "Different"}})["code"] == "op_reused"
    assert request("issue.update",2,issue=issue,op=uid(),incarnation=inc,expected=row["revision"],
                   patch={"priority":"high"},observed={"priority":"A"*64})["code"]=="invalid"
    assert run("issue", "list")["counts"]["open"] == 1
    assert run("issue", "get", "COR-1")["issue"] == issue
    assert request("issue.create", 2, **{**create, "issue": uid(), "op": uid(), "fields": {"title": "  "}})["code"] == "invalid"
    assert request("issue.get", 2, issue=issue, actor="other")["code"] == "invalid"
    assert request("github.refresh", 2)["code"] == "unsupported"
    db = home / (json.loads((home / "registry.json").read_bytes())["stores"][w] + ".sqlite")
    with pipe() as child:
        hello = dict(workspace=w, maxMinor=0, require=["issue.get", "issue.update", "changes.list"])
        v = exchange(child, "hello", **hello)["result"]
        assert v["schema"] == caps["schema"] and v["incarnation"] == inc
        before = exchange(child, "issue.get", issue=issue)["result"]
        independent = json.loads(subprocess.check_output([CLIENT, db, w, issue], timeout=30))
        assert independent["before"] == before["revision"]
        assert independent["after"]["revision"] != before["revision"]
        stale = dict(incarnation=inc, issue=issue, op=uid(), expected=before["revision"], patch={"status":"done"})
        result = exchange(child, "issue.update", **stale)
        assert result["error"]["code"] == "stale" and result["error"]["outcome"] == "unchanged"
        current = exchange(child, "issue.get", issue=issue)["result"]
        assert current["priority"] == "urgent"
        confirmed = {**stale, "op": uid(), "expected": current["revision"]}
        # Delay SQLite acquisition until the reader has accepted a cancel control.
        with sqlite3.connect(db) as db_lock:
            db_lock.execute("BEGIN IMMEDIATE")
            waiting = packet("issue.update", **confirmed)
            child.stdin.write(encode(waiting) + encode(packet("cancel", requestId=waiting["id"])))
            child.stdin.flush()
            time.sleep(0.05)
            db_lock.rollback()
            cancelled = json.loads(child.stdout.readline())
            assert cancelled["id"] == waiting["id"] and cancelled["error"]["code"] == "cancelled", cancelled
        assert exchange(child,"issue.get",issue=issue)["result"]["revision"] == current["revision"]
        confirmed["op"] = uid()
        changed = exchange(child, "issue.update", **confirmed)["result"]
        assert changed["revision"] == exchange(child, "operation.get", op=confirmed["op"])["result"]["revision"]
        assert exchange(child, "issue.list", priority="urgent")["result"]["counts"]["open"] == 0
        assert exchange(child, "issue.list", showDone=True)["result"]["counts"]["total"] == 1
        assert exchange(child, "changes.list", limit=1)["result"]["items"]
        job = exchange(child, "workspace.export")["result"]["job"]
        contents = bytearray()
        for n in range(1025):
            part = exchange(child, "job.get", job=job, ordinal=str(n))["result"]
            contents.extend(base64.b64decode(part["data"], validate=True))
            if part["done"]:
                break
        assert part["done"] and len(contents) > 32
        assert part["integrity"] == dict(bytes=str(len(contents)), sha256=hashlib.sha256(contents).hexdigest())
        another = exchange(child, "workspace.export")["result"]["job"]
        assert exchange(child, "job.stop", job=another)["result"]["phase"] == "cancelled"
        assert exchange(child, "job.get", job=another, ordinal="0")["error"]["code"] == "absent"
        child.stdin.close()
        assert child.wait(timeout=10) == 0
    assert run("issue", "get", issue)["status"] == "done"
    # Two processes must not both accept a write with the same revision.
    def race(status):
        p = {**confirmed, "expected":changed["revision"], "op":uid(), "patch":{"status":status}}
        return p, subprocess.run([BIN,"request","--json"],input=encode(packet("issue.update",**p)),
                                  capture_output=True,timeout=30)
    with ThreadPoolExecutor(max_workers=2) as pool:
        racers = list(pool.map(race, ["review", "progress"]))
    assert sum(proc.returncode == 0 for _, proc in racers) == 1
    for intent, proc in racers:
        assert not proc.stderr
        reply = json.loads(proc.stdout)
        if not proc.returncode:
            assert request("operation.get",op=intent["op"]) == reply["result"]
        else:
            error = reply["error"]
            assert (proc.returncode, error["code"]) in {(4,"stale"),(6,"busy")}
            assert error["outcome"] == "unchanged"
            assert request("operation.get",3,op=intent["op"])["code"] == "absent"
            retry = request("issue.update",4,**intent)
            assert retry["code"] == "stale" and retry["outcome"] == "unchanged"
            assert request("operation.get",3,op=intent["op"])["code"] == "absent"
    assert run("workspace","verify")["completed"]
    backup, export = home/"copy.backup", home/"copy.jsonl"
    run("workspace","backup",backup)
    run("workspace","export",export)
    for kind, source in (("import",export),("restore",backup)):
        new = run("workspace",kind,source)
        assert new["workspace"] != w and new["incarnation"] != inc
        assert run("--workspace", new["workspace"],"issue","get",issue)["key"] == "COR-1"
    with pipe() as killed:
        exchange(killed, "hello", **hello)
        killed.kill()
        assert killed.wait(timeout=10) != 0
    assert run("issue","get",issue)["key"] == "COR-1"
    # Force a pipe larger than its OS buffer and leave the result unread.
    large_issue = uid()
    request("issue.create", incarnation=inc, op=uid(), issue=large_issue,
            fields={"title":"Bounded output","body":"x"*8100})
    if sys.platform == "linux":
        import fcntl
        with pipe() as slow:
            exchange(slow, "hello", **hello)
            fcntl.fcntl(slow.stdout, fcntl.F_SETPIPE_SZ, 4096)
            slow.stdin.write(encode(packet("issue.get",issue=large_issue)))
            slow.stdin.flush()
            assert slow.wait(timeout=20) == 6
    full = run("workspace","sample","--synthetic")
    run("workspace","select",full["workspace"])
    for opts, name in [((), "open"), (("--priority","urgent"),"urgent"),
                       (("--assignee","me"),"mine"), (("--show-done",),"showDone")]:
        page = run("issue","list",*opts)
        assert page["counts"]["total"] == CASES["expect"]["V5"][name], (opts,page["counts"])
    assert run("issue","get","COR-128")["status"] == "progress"
    for query, name in [("all","open"), ("mine","mine"), ("urgent","urgent")]:
        assert run("view","count",body={"query":query})["counts"]["total"] == CASES["expect"]["V5"][name]
    catalog = run("view","list")
    capabilities = run("capabilities")
    schema = (ROOT/"contracts/local/v2/views.json").read_bytes()
    assert hashlib.sha256(schema).hexdigest() == capabilities["views"]["sha256"]
    assert run("schema","views") == json.loads(schema)
    key = uid()
    params = dict(id=key, op=uid(), incarnation=capabilities["incarnation"], scope="personal",
                  definition=catalog["builtin"]["urgent"], expected=catalog["personalRevision"])
    # The view UUID and the transport correlation ID are separate.
    saved = request("view.put", **params)
    assert run("view","put",body=params) == saved
    query = "personal/" + key
    rows = run("view","run",body={"query":query})
    assert rows["counts"] == request("issue.list",query="urgent")["counts"]
    with pipe() as reader:
        hello = dict(workspace=full["workspace"], maxMinor=0, require=["view.list","view.put"])
        assert exchange(reader,"hello",**hello)["result"]["views"] == capabilities["views"]
        assert exchange(reader,"issue.list",query=query)["result"] == rows
        assert exchange(reader,"issue.list",query=query,priority="high")["error"]["code"]=="invalid"
    for raw in [b"{}\n", b'{"v":2,"v":2}\n', b'{"v":2}', b'x'*262144+b'\n', b'{"x":"\\uD800"}\n',
                encode(packet("cancel",requestId="a")), encode(packet("issue.list")), encode(packet("hello", **{**hello,"require":["unsupported"]}))]:
        resp = subprocess.run([BIN,"serve","--stdio"],input=raw,capture_output=True,timeout=10)
        assert resp.returncode and "error" in json.loads(resp.stdout) and not resp.stderr
    print("headless: lost result, competing writer, stale change, durable retry, backup, export, Core and refusals passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as home:
        os.environ["FORMOLA_HOME"] = home
        test(Path(home))
        evaluation(Path(home))
