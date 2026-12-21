"""Build an unsigned Linux handoff archive. No keys, releases, publishing or downloads outside Cargo."""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import re
import subprocess as sp
import tarfile
import tempfile
import tomllib

from cost import CLI_LIMITS

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / ".local/artifacts"
META = ROOT / ".local/evidence"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def capture(*args):
    return sp.check_output(args,cwd=ROOT,text=True).strip()


def release_flags():
    home = Path(os.getenv("CARGO_HOME",Path.home()/".cargo")).resolve()
    return f"--remap-path-prefix={ROOT}=/formola\x1f--remap-path-prefix={home}=/cargo"


def build(product):
    if platform.system() != "Linux":
        raise SystemExit("Use an audited Linux build host")
    program = {"cli":"formola", "self-host":"formola-self-host"}[product]
    pkg = "formola-"+product
    home = Path(os.getenv("CARGO_HOME",Path.home()/".cargo")).resolve()
    target = capture("rustc","-vV").split("host: ")[1].splitlines()[0]
    if "linux" not in target or not capture("rustc","--version").startswith("rustc 1.100.1 "):
        raise SystemExit("Unsupported packaging compiler")
    env = {**os.environ,"CARGO_ENCODED_RUSTFLAGS":release_flags()}
    command = ["cargo","build","--release","--locked","-p",pkg,"--bin",program,
               "--message-format=json-render-diagnostics","--timings"]
    paths = {}
    binary = None
    with sp.Popen(command,env=env,cwd=ROOT,stdout=sp.PIPE) as proc:
        for line in proc.stdout:
            m = json.loads(line)
            if m.get("reason") == "compiler-artifact":
                if m["target"]["name"] == program and m.get("executable"):
                    binary = Path(m["executable"])
                manifest = Path(m["manifest_path"])
                if manifest.is_relative_to(ROOT) and not manifest.is_relative_to(home):
                    continue
                package = tomllib.loads(manifest.read_text())["package"]
                name = package["name"]
                version = package["version"]
                paths[name+"-"+version] = (package, manifest.parent)
        if proc.wait() or binary is None:
            raise SystemExit("Release build failed")
    runtime = capture("cargo","tree","--locked","--edges","normal","--prefix","none",
                      "-p",pkg,"--format","{p}").splitlines()
    if product == "cli" and any(re.search(
        r"^(?:formola-(?:web|github|sync|powers|self-host)|tokio|rustls|ureq|mls-rs|reqwest|aws-lc)",line)
                                for line in runtime):
        raise SystemExit("Extraneous component in CLI")
    with tempfile.TemporaryDirectory() as temp:
        file = Path(temp) / program
        sp.run(["strip","--strip-unneeded","-o",file,binary],check=True)
        file.chmod(0o700)
        data = file.read_bytes()
        if any(os.fsencode(p) in data for p in (ROOT,home,Path.home())):
            raise SystemExit("Unredacted build path")
        linked = re.findall(r"Shared library: \[(.*?)\]",capture("readelf","-d",file))
        if not all(re.fullmatch(r"(?:lib(c|m|gcc_s|pthread|dl|rt|resolv)\.so\.[0-9]+|ld-linux-.*\.so\.[0-9]+)",x)
                   for x in linked):
            raise SystemExit(f"Review dynamic dependencies {linked}")
        if product=="cli":
            actual = json.loads(capture(file,"schema","--json"))
            if actual["result"]!=json.loads((ROOT/"contracts/local/v2/schema.json").read_bytes()):
                raise SystemExit("Wrong embedded schema")
    files = {program: data}
    if product == "cli":
        for name in ["schema.json","manifest.json","vectors.json","views.json","view-pages.json"]:
            files["contracts/"+name] = (ROOT/"contracts/local/v2"/name).read_bytes()
        files["README.md"] = (ROOT/"apps/cli/README.md").read_bytes()
    else:
        files["README.md"] = (ROOT/"services/self-host/README.md").read_bytes()
    licenses = {}
    for key,(meta,folder) in sorted(paths.items()):
        texts = sorted(p for p in folder.iterdir()
                       if p.is_file() and p.name.upper().startswith(("LICENSE","LICENCE","COPYING","NOTICE")))
        if not texts or not (meta.get("license") or meta.get("license-file")):
            raise SystemExit("Review license of "+key)
        licenses[key] = meta.get("license",meta.get("license-file"))
        for path in texts:
            files[f"notices/{key}/{path.name}"] = path.read_bytes()
    rust = Path(capture("rustc","--print","sysroot")) / "share/doc/rust/COPYRIGHT-library.html"
    files["notices/rust-library.html"] = rust.read_bytes()
    files["notices/sqlite.txt"] = b"SQLite is in the public domain. https://sqlite.org/copyright.html\n"
    files["notices/inventory.json"] = json.dumps(licenses,sort_keys=True,indent=2).encode()
    files["SHA256SUMS"] = "".join(f"{sha(content)}  {key}\n" for key,content in sorted(files.items())).encode()
    OUT.mkdir(exist_ok=True,parents=True)
    META.mkdir(exist_ok=True,parents=True)
    archive = OUT/f"{program}-{target}.tar.gz"
    with archive.open("wb") as raw, gzip.GzipFile(filename="",mode="wb",fileobj=raw,mtime=0) as gz:
        with tarfile.open(fileobj=gz,mode="w|") as package:
            for key,content in sorted(files.items()):
                meta = tarfile.TarInfo(key)
                meta.size = len(content)
                meta.mode = 0o755 if key==program else 0o644
                package.addfile(meta,io.BytesIO(content))
    with tarfile.open(archive) as package:
        if package.getnames()!=sorted(files) or any(package.extractfile(k).read()!=v for k,v in files.items()):
            raise SystemExit("Failed archive readback")
    result = dict(program=program,target=target,compiler=capture("rustc","--version"),
                  lock=sha((ROOT/"Cargo.lock").read_bytes()), sha256=sha(archive.read_bytes()),
                  executable=sha(data), binary=len(data),download=archive.stat().st_size,
                  installed=sum(map(len,files.values())), linked=linked, build_dependencies=len(paths))
    result["proposed_size_check"] = (all(result[key] <= cap for key,cap in CLI_LIMITS.items())
                                     if product == "cli" else None)
    payload = json.dumps(result,indent=2,sort_keys=True).encode()+b"\n"
    (META/(sha(payload)+".json")).write_bytes(payload)
    print(payload.decode())
    if result["proposed_size_check"] is False:
        raise SystemExit("CLI archive exceeds PERF-01")


if __name__=="__main__":
    p = argparse.ArgumentParser()
    p.add_argument("product",choices=["cli","self-host"])
    build(p.parse_args().product)
