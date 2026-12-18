"""Check the pinned baseline, local contract and affected validation lanes offline."""
import argparse
import hashlib
import json
import pathlib
import subprocess
import sys
from copy import deepcopy

from jsonschema import Draft202012Validator

ROOT = pathlib.Path(__file__).resolve().parents[1]
PIN = "2f8ce11cd1853f8b848bcc50eb3c79074b17eb61"
DIGEST = "44895c459c459059134ed746d15cd9bc6cd6b857fb7d7ebacd0f9c81f0332ec0"
LOCAL = ROOT / "contracts/local/v2"
LANES = {"native", "web", "sync", "powers", "hosted"}
FOLLOW = {"core": {"native", "web", "sync", "powers"}, "native": {"sync", "powers"}}


def require(value, message):
    if not value:
        raise ValueError(message)


def sha(contents):
    return hashlib.sha256(contents).hexdigest()


def governance(pin):
    expected = dict(source="https://github.com/Formo-la/Bible.git", version="4.0.0",
                    tag="bible-v4.0.0", commit=PIN, sha256=DIGEST, format=2,
                    snapshot="governance/snapshot", profile="docs/genesis/README.md")
    require(pin == expected, "unreviewed pin")
    files = []
    base = ROOT / pin["snapshot"]
    require(not base.is_symlink() and (ROOT / pin["profile"]).is_file(), "invalid pin paths")
    for path in base.rglob("*"):
        require(not path.is_symlink() and (path.is_file() or path.is_dir()), "unsafe entry")
        if path.is_file():
            files.append(path.relative_to(base).as_posix().encode() + b"\0"
                         + sha(path.read_bytes()).encode() + b"\n")
    require(sha(b"".join(sorted(files))) == DIGEST, "snapshot mismatch")


def unique(pairs):
    require(len(dict(pairs)) == len(pairs), "duplicate field")
    return dict(pairs)


def load(path):
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def vectors(schema, cases):
    Draft202012Validator.check_schema(schema)
    check = Draft202012Validator(schema)
    for i, value in enumerate(cases["valid"]):
        require(check.is_valid(value), f"valid case {i} rejected")
    for i, value in enumerate(cases["invalid"]):
        require(not check.is_valid(value), f"invalid case {i} accepted")
    for raw in cases["rawInvalid"]:
        rejects(lambda: json.loads(raw, object_pairs_hook=unique), "duplicate field")
    require(set(cases["expect"]) == {f"V{i}" for i in range(1, 6)}, "missing outcomes")
    require(cases["expect"]["V5"]["open"] == 7, "wrong count")


def select(paths):
    needed = set()
    for path in paths:
        for prefix, target in [
            ("crates/formola-core/", "core"), ("crates/formola-store/", "native"),
            ("apps/cli/", "native"), ("crates/formola-protocol/", "native"),
            ("apps/web/", "web"), ("crates/formola-web/", "web"),
            ("crates/formola-sync/", "sync"), ("services/", "hosted"),
            ("integrations/", "powers"), ("contracts/machine/", "powers"),
            ("contracts/extensions/", "powers")
        ]:
            if path.startswith(prefix):
                needed.add(target)
                break
        else:
            if path.startswith(("contracts/sync/", "contracts/hosted/")):
                needed.update(["hosted", "sync"])
            elif not path.startswith(("docs/", "README.md")):
                return LANES.copy()
    for k in FOLLOW:
        if k in needed:
            needed.update(FOLLOW[k])
    return needed & LANES


def edges(graph):
    # Audit normal AND build dependencies, including inactive target declarations.
    for name, deps in graph.items():
        if name == "formola-core":
            allowed = {"serde", "serde_json", "sha2", "hex", "time", "uuid", "chrono", "thiserror"}
            require(set(deps) <= allowed, "forbidden core dependency")
        for dep in deps:
            if dep.startswith("formola-") and name.startswith("formola-"):
                allowed = {
                    "formola-protocol": {"formola-core"},
                    "formola-store": {"formola-core"},
                    "formola-web": {"formola-core"},
                    "formola-sync": {"formola-core", "formola-store"},
                    "formola-cli": {"formola-core", "formola-store", "formola-protocol",
                                    "formola-powers", "formola-github", "formola-sync"},
                    "formola-powers": {"formola-core", "formola-store", "formola-protocol"},
                    "formola-github": {"formola-core", "formola-store", "formola-protocol"}
                }
                require(dep in allowed.get(name, set()), "forbidden layer dependency")


def rejects(fn, why):
    try:
        fn()
    except ValueError as ex:
        if why in str(ex):
            return
        raise
    raise ValueError(f"negative control missed {why}")


def verify(args):
    lock = load(ROOT / "governance/bible.lock")
    governance(lock)
    schema = load(LOCAL / "schema.json")
    cases = load(LOCAL / "vectors.json")
    manifest = load(LOCAL / "manifest.json")
    for path, digest in manifest.items():
        require(sha((LOCAL / path).read_bytes()) == digest, f"unreviewed change to {path}")
    vectors(schema, cases)
    if args.graph:
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--locked", "--format-version", "1"], cwd=ROOT))
        edges({p["name"]: [d["name"] for d in p["dependencies"] if d["kind"] != "dev"]
               for p in metadata["packages"]})
    if args.break_contract:
        vectors(schema, {**cases, "valid": cases["invalid"]})
    bad = deepcopy(schema)
    bad["$defs"]["request"]["properties"]["v"] = {"const": 1}
    rejects(lambda: governance({**lock, "commit": "0" * 40}), "unreviewed pin")
    rejects(lambda: vectors(bad, cases), "valid case 0 rejected")
    rejects(lambda: edges({"formola-core": ["rusqlite"]}), "forbidden core dependency")
    require(select(["contracts/local/v2/schema.json"]) == LANES, "incomplete contract fan-out")
    require(select(["crates/formola-core/src/lib.rs"]) == LANES - {"hosted"}, "core closure")
    require(select(["apps/web/src/main.ts"]) == {"web"}, "web fan-out")
    require(select(["contracts/sync/frame.json"]) == {"sync", "hosted"}, "relay closure")
    print("pin, vectors, negative controls and affected lanes passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--break-contract", action="store_true")
    parser.add_argument("--graph", action="store_true")
    parser.add_argument("--paths", action="store_true")
    args = parser.parse_args()
    if args.paths:
        print(json.dumps(sorted(select(sys.stdin.read().splitlines()))))
    else:
        verify(args)
