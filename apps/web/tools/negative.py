"""Each control must fail for its intended reason. No source files are changed."""

import json
import subprocess
import tempfile
from pathlib import Path


def reject(args, reason):
    result = subprocess.run(
        args, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60
    )
    if result.returncode != 1 or reason not in result.stdout:
        raise SystemExit(f"Failed to detect {reason}. Check diagnostic configuration.")
    print("Rejected", reason)


with tempfile.TemporaryDirectory(dir=".") as path:
    folder = Path(path)
    source = folder / "negative.ts"
    source.write_text('import "node:fs";\n')
    reject(["biome", "lint", str(source)], "noRestrictedImports")
    config = folder / "tsconfig.json"
    config.write_text(json.dumps({"extends": "../tsconfig.json", "include": ["negative.ts"]}))
    source.write_text('import * as Effect from "effect/Effect";\nEffect.succeed(0);\n')
    reject(["effect-tsgo", "tsc@7.0.2", "-p", str(config), "--noEmit"], "floatingEffect")
