"""Fail closed on missing or unsuccessful CI lanes, including skipped matrix legs."""
import hashlib
import json
import os
from pathlib import Path


def aggregate(expected, observed):
    if set(expected) != set(observed) or any(v != "success" for v in observed.values()):
        raise ValueError("missing or failed validation")


def verify(folder, expected, commit):
    results = {}
    for path in folder.rglob("*.json"):
        raw = path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != path.stem:
            raise ValueError("invalid evidence hash")
        data = json.loads(raw)
        if "lanes" not in data:
            continue
        if data["commit"] != commit or not data["commands"] or not data.get("completed"):
            raise ValueError("wrong or incomplete evidence")
        for lane in data["lanes"]:
            if lane in results:
                raise ValueError("duplicate evidence")
            ok = all(row["expected"] == row["actual"] for row in data["commands"])
            results[lane] = "success" if ok else "failure"
    aggregate(expected, results)


if __name__ == "__main__":
    expected = json.loads(os.environ["LANES"])
    aggregate({"contracts", "checks"}, {
        "contracts": os.environ["CONTRACTS"],
        "checks": "success" if not expected and os.environ["RESULT"] == "skipped" else os.environ["RESULT"],
    })
    verify(Path("reports"), expected, os.environ["GITHUB_SHA"])
    print("Verified", sorted(expected))
