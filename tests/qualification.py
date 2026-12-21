"""Independent W1 to W3 checks. Run with the same profile as tests/headless.py."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import uuid

from headless import CLIENT, DIGEST, exchange, pipe, request, run, uid


def known(n):
    # Chosen ordering for rank ties, unrelated to issue creation order.
    return f"00000000-0000-4000-8000-{n:012x}"


def walk(call, method, **params):
    """Even an empty page can have a continuation. Never loop on a bad one."""
    rows = []
    seen = set()
    first = None
    for _ in range(160):
        page = call(method, **params)
        if first is None:
            first = page
        for name in ("viewSequence", "total", "done", "scopeDigest"):
            assert first.get(name) == page.get(name), (method, name)
        if page.get("counts") is not None and first.get("counts") is not None:
            assert page["counts"] == first["counts"]
        assert len(page.get("items", [])) <= params["limit"]
        rows.extend(page.get("items", []))
        if page["next"] is None:
            return rows, page
        assert 0 < len(page["next"]) <= 512 and page["next"] not in seen
        seen.add(page["next"])
        params["cursor"] = page["next"]
    raise AssertionError(f"nonterminating {method}")


def check_view(call, expected, **params):
    rows, page = walk(call, "issue.list", limit=2, **params)
    assert [r["key"] for r in rows] == [f"QAX-{n}" for n in expected], params
    _, count = walk(call, "issue.count", limit=2, **params)
    states = ["progress", "review", "todo", "backlog", "done", "canceled"]
    status = {1: "progress", 2: "canceled", 3: "done", 4: "review", 6: "backlog"}
    actual = [status.get(n, "todo") for n in expected]
    by_status = {s: actual.count(s) for s in states}
    counts = dict(total=len(expected), open=sum(by_status[s] for s in states[:4]),
                  byStatus=by_status)
    assert [r["status"] for r in rows] == actual
    assert count["counts"] == counts and count["viewSequence"] == page["viewSequence"]
    assert page["counts"] is None or page["counts"] == counts


def scenario(home, child, workspace):
    def call(method, error=None, **params):
        reply = exchange(child, method, **params)
        if error is not None:
            assert reply["error"]["code"] == error, (method, reply)
            assert reply["error"]["outcome"] == "unchanged"
            return
        assert "result" in reply, (method, reply)
        return reply["result"]

    caps = call("hello", workspace=workspace, maxMinor=0,
                require=["plan.move", "plan.list", "issue.deletePreview", "issue.count",
                         "issue.delete", "issue.restore", "comment.create", "changes.list"])
    assert caps["schema"]["sha256"] == DIGEST
    inc = caps["incarnation"]
    me = next(p["person"] for p in call("people.list")["items"] if p["me"])

    def write(method, error=None, **params):
        operation = uid()
        result = call(method, error, incarnation=inc, op=operation, **params)
        if error is None:
            assert result["op"] == operation and result["durability"] == "local"
            assert call("operation.get", op=operation) == result
        else:
            call("operation.get", "absent", op=operation)
        return result

    def get(i):
        return call("issue.get", issue=i)

    def head():
        return call("workspace.status")["head"]

    def move(i, parent, rank, error=None, **extra):
        return write("plan.move", error, issue=i, parent=parent, rank=rank,
                     viewSequence=head(), expected=get(i)["revision"], **extra)

    cycles = dict(anchor="2028-02-18", length=14, enabled=True)
    write("workspace.update", expected=call("workspace.settings")["revision"],
          patch=dict(cycles=cycles, palette={"Été": "teal"}))
    root, low, high, last = (known(n) for n in (1, 3, 2, 4))
    creations = [
        (root, dict(title="Review", body="界\r\nRévision", status="progress", cycle=1,
                    assignee=me, labels=["Été", "Z"])),
        (low, dict(title="Same", status="canceled", parent=root, rank="2")),
        (high, dict(title="Same", status="done", parent=root, rank="2")),
        (last, dict(title="Same", status="review")),
    ]
    for n, (i, fields) in enumerate(creations, 1):
        assert write("issue.create", issue=i, fields=fields)["key"] == f"QAX-{n}"
    for n in range(5, 13):
        fields = {"title": "Review"}
        if n == 6:
            fields["status"] = "backlog"
        write("issue.create", issue=known(n), fields=fields)
    before = get(root)
    assert before["body"] == "界\nRévision" and before["labels"] == ["Z", "Été"]
    source = dict(issue=root, revision=before["revision"], start=1, end=3)
    write("issue.create", "invalid", issue=known(13), fields={"title": "界"}, source=source)
    source["start"] = 0
    chosen = write("issue.create", issue=known(13), fields={"title": "界"}, source=source)
    assert chosen["key"] == "QAX-13" and get(root) == before

    # Numeric ranks, UUID ties, stale atomic rewrite, cycle rejection and detachment.
    move(last, root, "10")
    move(root, low, "0", "conflict")
    rows, plan = walk(call, "plan.list", key="QAX-1", limit=1)
    assert [r["issue"] for r in rows] == [high, low, last]
    assert (plan["done"], plan["total"]) == (1, 3)
    assert all(r["parentKey"] == "QAX-1" for r in rows)
    assert call("issue.list", status="canceled", limit=1)["items"][0]["parentKey"] == "QAX-1"
    assert all(r["plan"] == {"done": 0, "total": 0} for r in rows)
    move(high, low, "1")
    nested, _ = walk(call, "plan.list", issue=root, limit=1)
    assert nested[0]["plan"] == get(low)["plan"] == {"done": 1, "total": 1}
    move(high, root, "2")
    rewrite = [dict(issue=low, expected=get(low)["revision"], rank="1024"),
               dict(issue=high, expected=uid(), rank="0")]
    move(last, root, "512", "stale", rewrite=rewrite)
    assert [get(i)["rank"] for i in (low, high, last)] == ["2", "2", "10"]
    rewrite[1]["expected"] = get(high)["revision"]
    reordered = move(last, root, "512", rewrite=rewrite)
    assert reordered["children"] == [
        dict(issue=i, key=key, revision=get(i)["revision"], changed=["placement"])
        for i, key in [(low, "QAX-2"), (high, "QAX-3")]]
    move(last, None, None)
    assert get(last)["parent"] is None and get(last)["rank"] is None
    assert get(root)["plan"] == {"done": 1, "total": 2}

    # A separate embedding writes while the helper retains a view and a plan preview.
    stale = call("issue.list", limit=1)["next"]
    preview = call("issue.deletePreview", issue=root, action="delete")
    registry = json.loads((home / "registry.json").read_bytes())
    db = home / (registry["stores"][workspace] + ".sqlite")
    external = json.loads(subprocess.check_output([CLIENT, db, workspace, root], timeout=30))
    assert external["before"] == before["revision"]
    assert get(root)["priority"] == "urgent"
    assert call("operation.get", op=external["after"]["op"]) == external["after"]
    call("issue.list", "cursor_reset", limit=1, cursor=stale)
    write("issue.delete", "stale", issue=root, expected=get(root)["revision"],
          scopeDigest=preview["scopeDigest"], viewSequence=preview["viewSequence"])
    check_view(call, [1, 4, 5, 7, 8, 9, 10, 11, 12, 13, 6, 3], showDone=True, sortBy="key")
    check_view(call, [1, 4, 13, 12, 11, 10, 9, 8, 7, 5, 6])
    check_view(call, [1], assignee="me", priority="urgent", label="Été", text="RÉVIS", cycle=1)
    check_view(call, [2], status="canceled", assignee=None, cycle=None)
    check_view(call, [10], groupBy="none", text="qax-10")
    check_view(call, [], label="été")
    check_view(call, [4, 5, 6, 7, 8, 9, 10, 11, 12, 13], groupBy="none",
               sortBy="key", assignee=None, cycle=None)

    note = write("comment.create", issue=root, expected=get(root)["revision"],
                 comment=known(20), body="界", mentions=[dict(person=me, start=0, end=3)])
    reply = write("comment.create", issue=root, expected=note["revision"],
                  comment=known(21), body="Reply", replyTo=known(20))
    write("comment.react", issue=root, issueRevision=reply["revision"], plusOne=True,
          comment=known(21), expected=reply["commentRevision"])
    comments, _ = walk(call, "comment.list", issue=root, limit=1)
    assert comments[1]["plusOne"] == [me] and comments[1]["replyTo"] == known(20)

    def scope(action):
        rows, page = walk(call, "issue.deletePreview", issue=root, action=action, limit=2)
        expected = [known(n) for n in (20, 21, 1, 2, 3)]
        assert [r["target"] for r in rows] == expected
        digest = hashlib.sha256()
        fields = [action, workspace, inc, me, head(), root]
        for row in rows:
            fields.extend([row["kind"], row["target"], row["revision"]])
        for field in fields:
            raw = field.encode()
            digest.update(len(raw).to_bytes(4, "big") + raw)
        assert page["scopeDigest"] == digest.hexdigest()
        return dict(issue=root, expected=get(root)["revision"], viewSequence=head(),
                    scopeDigest=digest.hexdigest())

    cursor = call("workspace.status")["changeCursor"]
    intent = dict(**scope("delete"), incarnation=inc, op=uid())
    deleted = call("issue.delete", **intent)
    assert request("issue.delete", **intent) == deleted
    assert deleted["children"] == [
        dict(issue=i, key=key, revision=get(i)["revision"], changed=["life"])
        for i, key in [(high, "QAX-3"), (low, "QAX-2")]]
    call("comment.list", "absent", issue=root)
    # The only cycle assignment lives in Trash. A partial write snapshot
    # must still find it before permitting a schedule migration.
    schedule = call("workspace.settings")
    write("workspace.update", "conflict", expected=schedule["revision"],
          patch={"cycles": dict(cycles, anchor="2028-02-19")})
    assert call("workspace.settings") == schedule
    check_view(call, [1, 2, 3], view="trash", sortBy="key", groupBy="none")
    check_view(call, [1, 3, 2], view="trash", groupBy="none")
    changes, _ = walk(call, "changes.list", cursor=cursor, limit=1)
    assert [(r["sequence"], r["ordinal"], r["op"]) for r in changes] == [
        (deleted["sequence"], str(i), deleted["op"]) for i in range(3)]
    assert {r["target"] for r in changes} == {root, low, high}
    write("issue.restore", **scope("restore"))
    assert call("comment.list", issue=root)["items"] == comments
    check_view(call, [], view="trash")
    assert run("issue", "get", "QAX-1") == get(root)
    return get(root)


def conflicts(home):
    issue, a, b = known(50), known(51), known(52)
    source = home / "old.json"
    old = {"name": "Prior", "schema": 1, "issues": [
        {"issue": issue, "title": "Original", "status": "open",
         "candidates": {"title": {b: "Right", a: "Left"}}}]}
    source.write_text(json.dumps(old), encoding="utf-8")
    migrated = run("workspace", "migrate-v1", source)
    assert json.loads(source.read_bytes()) == old
    run("workspace", "select", migrated["workspace"])
    row = run("issue", "get", "PRI-1")
    digest = hashlib.sha256(uuid.UUID(a).bytes + uuid.UUID(b).bytes).hexdigest()
    assert row["title"] == "Right" and row["conflicts"] == ["title"]
    assert row["observed"]["title"] == digest and row["status"] == "todo"
    page = run("issue", "list", "--text", "left")
    assert page["items"][0]["matchedAlternative"] == "title"
    options, _ = walk(request, "issue.alternatives", revision=row["revision"],
                      issue=issue, field="title", limit=1)
    assert [(r["value"], r["tags"], r["displayed"]) for r in options] == [
        ("Right", [b], True), ("Left", [a], False)]
    choose = dict(incarnation=migrated["incarnation"], expected=row["revision"],
                  issue=issue, patch={"title": "Left"})
    for observed, reason in [({}, "conflict"), ({"title": "0" * 64}, "stale")]:
        op = uid()
        assert request("issue.resolve", 4, **choose, op=op, observed=observed)["code"] == reason
        assert request("operation.get", 3, op=op)["code"] == "absent"
        assert request("issue.get", issue=issue) == row
    request("issue.resolve", **choose, op=uid(), observed={"title": digest})
    resolved = request("issue.get", issue=issue)
    assert resolved["title"] == "Left" and resolved["conflicts"] == []
    assert run("workspace", "verify")["completed"]


def test(home):
    workspace = run("workspace", "create", body={"name": "Q&A"})["workspace"]
    run("workspace", "select", workspace)
    with pipe() as child:
        timer = threading.Timer(90, child.kill)
        timer.start()
        try:
            row = scenario(home, child, workspace)
            child.stdin.close()
            assert child.wait(timeout=10) == 0 and not child.stderr.read()
        finally:
            timer.cancel()
            if child.poll() is None:
                child.kill()
    assert run("workspace", "verify")["completed"]
    output = home / "audit.jsonl"
    run("workspace", "export", output)
    lines = output.read_bytes().splitlines(keepends=True)
    trailer = json.loads(lines.pop())
    assert hashlib.sha256(b"".join(lines)).hexdigest() == trailer["sha256"]
    assert trailer["counts"]["issue"] == 13 and trailer["counts"]["comment"] == 2
    records = [json.loads(line) for line in lines[1:]]
    root = next(r["value"] for r in records if r["id"] == known(1))
    assert root["revision"] == row["revision"]
    assert list(root["fields"]["priority"].values()) == ["urgent"]
    fork = run("workspace", "import", output)
    assert fork["workspace"] != workspace
    new = run("--workspace", fork["workspace"], "issue", "get", known(1))
    assert new["revision"] != row["revision"]
    for field in ("title", "key", "priority", "plan", "observed", "cycle", "assignee"):
        assert new[field] == row[field], field
    conflicts(home)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without Python optimization so checks execute")
    with tempfile.TemporaryDirectory() as work:
        os.environ["FORMOLA_HOME"] = str(Path(work).resolve())
        test(Path(work))
    print("Qualified local views, plans, Discussion, recovery and conflict choices")
