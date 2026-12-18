"""Review tracked inputs and first-party boundaries. Report paths, never matched data."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess as sp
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
                      and package["integrity"].startswith("sha512-"),path)
        if path.name=="Cargo.lock":
            for package in tomllib.loads(data.decode())["package"]:
                if package.get("source"):
                    check(package["source"]=="registry+https://github.com/rust-lang/crates.io-index"
                          and len(package["checksum"])==64,path)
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


def graph():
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
        graph()
