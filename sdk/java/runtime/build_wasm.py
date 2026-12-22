"""Build the WASI reactor in the checkout's normal Cargo cache."""

import json
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(__file__).resolve().parents[3]
build = subprocess.run(
    ["cargo", "build", "--locked", "--no-default-features", "--features", "host-protocols", "--example", "wasi_company",
     "--target", "wasm32-wasip1", "--profile", "wasm-release", "--message-format=json-render-diagnostics"],
    cwd=root, check=True, stdout=subprocess.PIPE, text=True,
)
# Resolve the actual artifact even with a custom CARGO_TARGET_DIR.
artifacts = (json.loads(line) for line in build.stdout.splitlines())
[wasm] = [file for artifact in artifacts
          if artifact["reason"] == "compiler-artifact" and artifact["target"]["name"] == "wasi_company"
          for file in artifact["filenames"] if file.endswith(".wasm")]
out = Path(sys.argv[1]) / "com/kwtycoon/runtime"
out.mkdir(parents=True, exist_ok=True)
shutil.copyfile(wasm, out / "company.wasm")
