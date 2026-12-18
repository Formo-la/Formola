"""Build the Swift process library independently. Then exercise two real children."""
from pathlib import Path
import json
import os
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CLI = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/formola"
with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp).resolve()
    stub = home / "wrong-major"
    stub.write_text("#!/bin/sh\nread -r frame\nprintf '%s\\n' '{\"v\":1,\"id\":\"wrong\",\"result\":{}}'\n")
    stub.chmod(0o700)
    data = subprocess.check_output([CLI, "workspace", "create", "--json"],
                                   input=b'{"name":"Core"}\n', env={"FORMOLA_HOME": str(home)})
    workspace = json.loads(data)["result"]["workspace"]
    subprocess.run(["swift", "test", "--jobs", "2", "--package-path", "apps/mac"],
                   env={**os.environ, "TEST_HELPER": str(CLI), "TEST_HOME": str(home),
                        "TEST_WORKSPACE": workspace, "TEST_STUB": str(stub)}, check=True, cwd=ROOT)
