"""Review tracked inputs and first-party boundaries. Report paths, never matched data."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
SECRET = re.compile(rb"-----BEGIN (?:[A-Z0-9]+ )?PRIVATE KEY-----|(?:github_pat_|gh[pousr]_)[A-Za-z0-9_]{24,}|(?:AKIA|ASIA)[A-Z0-9]{16}|https?://[^/\s]{1,90}:[^/\s]{1,90}@|(?:sk-proj-|xox[baprs]-)[a-zA-Z0-9_-]{20,}")
LOCAL = re.compile(rb"/(?:Users|home)/[A-Za-z0-9_-]+/|/workspace/(?:sys|Formola)/|[a-zA-Z]:\\Users\\")
FORBIDDEN = {"target","node_modules","dist","gen",".wrangler",".build",".cloudflare",".local","__pycache__"}
CORE = set("""block-buffer cfg-if cpufeatures crypto-common deranged digest formola-core
hex hybrid-array itoa memchr num-conv powerfmt proc-macro2 quote serde serde_core
serde_derive serde_json sha2 syn time time-core typenum unicode-ident uuid zmij libc""".split())


def check(ok, path):
    if not ok:
        raise ValueError(f"Review {path}")


def npm_license(key, package):
    license_id = package.get("license")
    if license_id in {"Apache-2.0", "BSD-3-Clause", "CC0-1.0", "ISC",
                      "MIT", "MIT OR Apache-2.0", "0BSD"}:
        return True
    # Platform binaries of the development tools are never distribution inputs.
    name = key.split("node_modules/")[-1]
    if package.get("dev") is not True:
        return False
    if name == "lightningcss" or name.startswith("lightningcss-"):
        return license_id == "MPL-2.0"
    if name.startswith("@img/sharp-"):
        return license_id in {"LGPL-3.0-or-later", "Apache-2.0 AND LGPL-3.0-or-later",
                              "Apache-2.0 AND LGPL-3.0-or-later AND MIT"}
    return False


def verify_downloads(home=None):
    """Cargo trusts some pre-existing archives. Hash before extraction or build scripts."""
    lock = tomllib.loads((ROOT/"Cargo.lock").read_text())
    expected = {f"{p['name']}-{p['version']}.crate":p["checksum"]
                for p in lock["package"] if p.get("source")}
    cache = Path(home or os.getenv("CARGO_HOME", Path.home()/".cargo"))/"registry/cache"
    count = 0
    for path in cache.glob("*/*.crate"):
        if path.name not in expected:
            continue
        check(not path.is_symlink() and path.is_file(), "unsafe cached crate")
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        check(digest == expected[path.name], ("cached crate checksum",path.name))
        count += 1
    print("Verified", count, "cached crate archives against Cargo.lock")


def files():
    pending = sp.check_output(["git","ls-files","--cached","-z"],cwd=ROOT)
    n = 0
    for raw in pending.split(b"\0"):
        if not raw:
            continue
        path = Path(raw.decode())
        file = ROOT/path
        check(not FORBIDDEN.intersection(path.parts) and not file.is_symlink(),path)
        check(not path.name.startswith((".env",".dev.vars")) and path.suffix not in
              {".db",".sqlite",".pem",".key",".pfx",".pyc",".wasm",".bin",".tar",".gz"},path)
        data = file.read_bytes()
        check(len(data)<=2_000_000 and b"\0" not in data and not SECRET.search(data),path)
        if path.parts[0] not in {"docs","governance"}:
            check(not LOCAL.search(data),path)
        if path.name=="package-lock.json":
            packages = json.loads(data)["packages"]
            for key,package in packages.items():
                if not key:
                    continue
                check(npm_license(key,package), (path,key,"license"))
                check(package["resolved"].startswith("https://registry.npmjs.org/")
                      and re.fullmatch(r"sha512-[A-Za-z0-9+/]{86}==",package["integrity"]), path)
                if package.get("hasInstallScript"):
                    # CI installs with scripts disabled. Re-review any new declared hooks.
                    check((key,package["version"]) in {
                        ("node_modules/fsevents","2.3.3"), ("node_modules/esbuild","0.28.2"),
                        ("node_modules/workerd","1.20261216.1")}, (path,key,"install script"))
        if path.name=="Cargo.lock":
            for package in tomllib.loads(data.decode())["package"]:
                if package.get("source"):
                    check(package["source"]=="registry+https://github.com/rust-lang/crates.io-index"
                          and re.fullmatch("[0-9a-f]{64}",package["checksum"]),path)
        if path.suffix in {".ts",".tsx",".mts",".cts"}:
            check(path.parts[:2] == ("apps","web") or
                  path.parts[:2] in {("services", name) for name in ("relay","accounts","publication")} or
                  path.as_posix() in {"services/boundary.ts","services/host-schema.ts"},
                  (path,"unreviewed TypeScript package"))
        if path.name=="package.json" and path.parts[0] in {"services","apps"}:
            pkg = json.loads(data)
            check(pkg["private"] and pkg["dependencies"].get("effect")=="4.2.1"
                  and pkg["devDependencies"]["typescript"]=="7.0.2"
                  and pkg["devDependencies"]["@effect/tsgo"]=="0.78.0",path)
        if path.suffix==".rs" and path.parts[:3]==("crates","formola-core","src"):
            check(not re.search(rb"std\s*::\s*(fs|io|net|process|env|thread|os)|SystemTime|new_v4\(|std::time::Instant",data),path)
        n+=1
    check(not npm_license("node_modules/@img/sharp-linux-x64",
                          {"license":"LGPL-3.0-or-later","dev":False}), "runtime license boundary")
    print("Screened",n,"tracked inputs")


def tree(package):
    output = sp.check_output(["cargo","tree","-p","formola-"+package,"--locked",
                             "--edges","normal,build","--prefix","none","--format","{p}"],
                             cwd=ROOT,text=True)
    return sorted({tuple(row.split()[:2]) for row in output.splitlines()})


def reject_dependency():
    # Exercise the actual Cargo manifest reader, including renames and build-only edges.
    from check import declared_edges, rejects
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        source = (ROOT/"crates/formola-core/Cargo.toml").read_text()
        (folder/"Cargo.toml").write_text(source + '\n[build-dependencies]\nalias={package="rusqlite",version="0.44"}\n')
        (folder/"src").mkdir()
        (folder/"src/lib.rs").touch()
        meta = json.loads(sp.check_output(
            ["cargo","metadata","--no-deps","--locked","--offline","--format-version","1",
             "--manifest-path",folder/"Cargo.toml"], cwd=ROOT))
        rejects(lambda: declared_edges(meta), "forbidden core dependency")


def graph():
    reject_dependency()
    reports = {}
    for name in ["core","protocol","store","cli"]:
        deps = tree(name)
        names = {d[0] for d in deps}
        if name=="core":
            check(names<=CORE,sorted(names-CORE))
        check(not names.intersection({"formola-sync","formola-powers","formola-github",
              "formola-publication","formola-self-host","formola-web","tokio","ureq","reqwest",
              "rustls","openssl","aws-lc-rs","mls-rs","wasm-bindgen","sqlx"}),name)
        check(name not in {"core","protocol"} or "libsqlite3-sys" not in names,name)
        reports[name]=deps
    data = json.dumps(reports,sort_keys=True,indent=2).encode()+b"\n"
    out = ROOT/".local/evidence"
    out.mkdir(parents=True,exist_ok=True)
    (out/(hashlib.sha256(data).hexdigest()+".json")).write_bytes(data)
    print("Resolved minimal graphs", {k:len(v) for k,v in reports.items()})


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--graph",action="store_true")
    args=parser.parse_args()
    files()
    if args.graph:
        verify_downloads()
        graph()
