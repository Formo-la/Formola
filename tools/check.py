"""Check the pinned baseline, local contract and affected validation lanes offline."""
import argparse
from required import aggregate
import protocol
import hashlib
import json
import pathlib
import subprocess
import sys
import re
from urllib.parse import unquote
from copy import deepcopy


ROOT = pathlib.Path(__file__).resolve().parents[1]
PIN = "2f8ce11cd1853f8b848bcc50eb3c79074b17eb61"
DIGEST = "44895c459c459059134ed746d15cd9bc6cd6b857fb7d7ebacd0f9c81f0332ec0"
LOCAL = ROOT / "contracts/local/v2"
LANES = {"native", "web", "sync", "powers", "relay", "accounts", "publication", "mac","publication-client"}
FOLLOW = {
    "core": {"store", "protocol"},
    # Swift drives the real private replica worker and loopback relay.
    # A Worker-only edit does not change either native executable.
    "replica": {"accounts", "mac"},
    "self-host": {"relay", "mac"},
    "publication": {"publication-client","accounts"},
    # The account and publication drivers open real workspaces in the Worker suite.
    "store": {"relay", "native", "powers", "web", "mac"},
    "protocol": {"native", "web", "powers", "mac"},
    "cli": {"native", "powers", "mac"},
    "relay": {"sync", "accounts", "publication"},
    "accounts": {"publication","relay"},
}
ROUTES = {
    "integrations/publication/":"publication",
    "crates/formola-core/":"core", "crates/formola-protocol/":"protocol",
    "crates/formola-store/":"store", "apps/cli/":"cli", "apps/mac/":"mac",
    "apps/web/":"web", "crates/formola-web/":"web", "crates/formola-sync/":"replica",
    "services/accounts/":"accounts", "services/publication/":"publication",
    "services/relay/":"relay", "services/self-host/":"self-host",
    "services/boundary.ts":"relay", "services/host-schema.ts":"relay",
    "services/build-policy.sh":"relay","services/capacity.py":"relay","services/verify.py":"relay",
    "contracts/sync/":"replica", "contracts/hosted/":"replica",
    "contracts/extensions/":"powers","contracts/machine/":"powers","integrations/powers/":"powers",
    "integrations/github/":"powers", "tests/qualification.py":"native",
    "tests/headless.py":"native", "tests/native.py":"mac", "tests/stress.py":"native",
}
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
    from jsonschema import Draft202012Validator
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


def changed(raw):
    return select([p.decode("utf-8", "surrogateescape") for p in raw.split(b"\0") if p])


def select(paths):
    needed = set()
    for path in paths:
        if path == "README.md" or (path.startswith(("docs/systems/", "docs/qualification/"))
                                  and path.endswith(".md")):
            continue
        # Changes to the dependency graph itself cover both old and new consumers.
        if path.endswith("/Cargo.toml"):
            return LANES.copy()
        target = next((v for k,v in ROUTES.items() if path == k or
                       (k.endswith("/") and path.startswith(k))), None)
        if not target:
            return LANES.copy()
        needed.add(target)
    while True:
        extended = needed.union(*(FOLLOW.get(k, set()) for k in needed))
        if extended == needed:
            return needed & LANES
        needed = extended


def docs():
    # Use the index to exclude generated dependency trees and release products.
    files = subprocess.check_output(["git", "ls-files", "-z", "--", "*.md"], cwd=ROOT)
    for name in files.decode().split("\0"):
        if not name:
            continue
        source = ROOT / name
        for ref in re.findall(r"\]\(([^)\s]+)\)", source.read_text()):
            if ref.startswith(("https://", "http://", "mailto:", "#")):
                continue
            path = unquote(ref.split("#")[0])
            dest = (source.parent / path).resolve()
            require(dest.is_relative_to(ROOT) and dest.exists(), f"broken link in {name} to {ref}")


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
                    "formola-web": {"formola-core","formola-protocol"},
                    "formola-sync": {"formola-core", "formola-store"},
                    "formola-cli": {"formola-core", "formola-store", "formola-protocol",
                                    "formola-powers", "formola-github", "formola-sync"},
                    "formola-powers": {"formola-core", "formola-store", "formola-protocol"},
                    "formola-publication": {"formola-core", "formola-store"},
                    "formola-github": {"formola-core", "formola-store", "formola-protocol"}
                }
                require(dep in allowed.get(name, set()), "forbidden layer dependency")


def declared_edges(metadata):
    edges({p["name"]: [d["name"] for d in p["dependencies"] if d["kind"] != "dev"]
           for p in metadata["packages"]})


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
    docs()
    schema = load(LOCAL / "schema.json")
    cases = load(LOCAL / "vectors.json")
    manifest = load(LOCAL / "manifest.json")
    require(set(manifest) == {"schema.json", "vectors.json"}, "incomplete contract manifest")
    for path, digest in manifest.items():
        require(sha((LOCAL / path).read_bytes()) == digest, f"unreviewed change to {path}")
    protocol.verify(schema, manifest["schema.json"], protocol.TABLE.read_bytes())
    vectors(schema, cases)
    if args.graph:
        from audit import verify_downloads
        verify_downloads()
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--locked", "--format-version", "1"], cwd=ROOT))
        declared_edges(metadata)
    if args.break_contract:
        vectors(schema, {**cases, "valid": cases["invalid"]})
    bad = deepcopy(schema)
    bad["$defs"]["request"]["properties"]["v"] = {"const": 1}
    rejects(lambda: governance({**lock, "commit": "0" * 40}), "unreviewed pin")
    rejects(lambda: vectors(bad, cases), "valid case 0 rejected")
    rejects(lambda: edges({"formola-core": ["rusqlite"]}), "forbidden core dependency")
    require(select(["contracts/local/v2/schema.json"]) == LANES, "incomplete contract fan-out")
    require(select(["crates/formola-core/src/lib.rs"]) == LANES, "core closure")
    require(select(["crates/formola-store/src/database.rs"]) == LANES, "store driver closure")
    require(select(["crates/formola-protocol/src/lib.rs"]) == {"native","mac","powers","web"}, "protocol scope")
    require(changed(b"apps/web/client.ts\0apps/mac/Package.swift\0") == {"web","mac"}, "git path decoding")
    require(changed(b"docs/old\0crates/formola-core/src/lib.rs\0") == select(["crates/formola-core/src/lib.rs"]), "rename fan-out")
    require(select(["apps/web/src/main.ts"]) == {"web"}, "web fan-out")
    require(select(["contracts/sync/frame.json"]) == {"relay", "sync","accounts","publication","publication-client","mac"}, "relay closure")
    require(select(["apps/cli/src/main.rs"]) == {"native","mac","powers"}, "cli closure")
    require(select(["services/publication/src/index.ts"]) == {"relay","sync","accounts","publication","publication-client"}, "service scope")
    remote = select(["services/relay/src/index.ts"])
    require(select(["integrations/publication/src/https.rs"]) == remote, "missing publication client")
    for joined in ["crates/formola-sync/src/accounts.rs","crates/formola-sync/src/exchange.rs",
                   "crates/formola-sync/src/bin/formola-sync.rs","services/self-host/src/main.rs",
                   "contracts/hosted/relay.json"]:
        require(select([joined]) == remote | {"mac"}, "missing private worker or Worker exchange")
    from lane import placement
    for change in [LANES, {"sync"}, {"sync","relay"}, set()]:
        placed = placement(change)
        require(set().union(*placed.values()) == change, "missing scheduled checks")
        require(sum(map(len, placed.values())) == len(change), "duplicate scheduled checks")
    require(placement({"sync"})["rust"] == {"sync"}, "unrelated Worker build")
    require(placement(LANES)["services"] == {"accounts","relay","publication","sync"}, "joined sync")
    require(select(["tests/stress.py"]) == {"native"}, "Linux stress-only change")
    require(select(["docs/systems/README.md"]) == set(), "docs scope")
    for path in [".cargo/config.toml", "docs/genesis/budgets.md", "docs/systems/example.rs", "tests/native.pyX",
                 "integrations/unknown/new", "apps/cli/Cargo.toml", "services/unknown.ts"]:
        require(select([path]) == LANES, "unknown or shared input")
    rejects(lambda: aggregate({"native","web"},{"native":"success"}),"missing or failed")
    rejects(lambda: aggregate({"native"},{"native":"failure"}),"missing or failed")
    rejects(lambda: edges({"formola-store":["formola-sync"]}), "forbidden layer")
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
