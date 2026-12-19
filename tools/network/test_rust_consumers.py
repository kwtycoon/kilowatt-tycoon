"""Run the Rust examples as separate applications with no workspace features."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EXAMPLES = [
    ("single-station", "kwt-engine", "station", ["northstar"]),
    ("multi-site", "kwt-server", "multi_site", []),
    ("company-host", "kwt-company", "company_host", []),
]


def check(directory, tag):
    # Share compilation artifacts only. Cargo resolves each application on its own.
    target = Path(os.environ.get("CARGO_TARGET_DIR", directory / "target")).resolve()
    env = {**os.environ, "CARGO_TARGET_DIR": str(target)}
    # A rustup directory override stops applying when Cargo runs in /tmp.
    if shutil.which("rustup"):
        toolchain = subprocess.check_output(
            ["rustup", "show", "active-toolchain"], cwd=ROOT, text=True
        )
        env["RUSTUP_TOOLCHAIN"] = toolchain.split()[0]
    env.pop("KWT_MAPS", None)
    run_dir = directory / "run"
    run_dir.mkdir()
    for name, crate, source, features in EXAMPLES:
        project = directory / name
        (project / "src").mkdir(parents=True)
        package = ROOT / "crates" / crate
        example = package / "examples" / f"{source}.rs"
        main = project / "src/main.rs"
        if tag:
            # Use the example and dependency from exactly the same local Git tag.
            spec = f"refs/tags/{tag}:{example.relative_to(ROOT).as_posix()}"
            main.write_bytes(subprocess.check_output(["git", "show", spec], cwd=ROOT))
            origin = f"git = {json.dumps(ROOT.as_uri())}, tag = {json.dumps(tag)}"
        else:
            shutil.copyfile(example, main)
            origin = f"path = {json.dumps(str(package))}"
        (project / "Cargo.toml").write_text(
            f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2024"\n'
            f'[workspace]\n[dependencies]\n{crate} = {{ {origin}, features = {json.dumps(features)} }}\n'
        )
        subprocess.run(["cargo", "build"], cwd=project, env=env, check=True)
        exe = name + (".exe" if os.name == "nt" else "")
        shutil.copy2(target / "debug" / exe, run_dir / exe)
        subprocess.run([run_dir / exe], cwd=run_dir, env=env, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", help="Check a local release tag instead of the working tree")
    with tempfile.TemporaryDirectory() as root:
        check(Path(root), parser.parse_args().tag)
