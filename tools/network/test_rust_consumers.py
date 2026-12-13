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
    ("single-station", "crates/kwt-engine/examples/station.rs", ["kwt-engine"]),
    ("controller", "crates/kwt-server/examples/controller.rs", ["kwt-server"]),
    ("multi-site", "crates/kwt-server/examples/multi_site.rs", ["kwt-server"]),
    ("company-host", "crates/kwt-company/examples/company_host.rs", ["kwt-company"]),
    ("game-host", "crates/kwt-company/examples/game_host.rs", ["kwt-company", "serde", "serde_json"]),
    ("protocol-host", "examples/protocol_host.rs", ["kwt-company", "kwt-ocpp", "kwt-ocpi", "serde_json"]),
]


def dependency(crate, tag, commit):
    if crate == "serde":
        return 'serde = { version = "1", features = ["derive"] }'
    if crate == "serde_json":
        return 'serde_json = "1"'
    if commit:
        reference = f"tag = {json.dumps(tag)}" if tag else f"rev = {json.dumps(commit)}"
        source = f"git = {json.dumps(ROOT.as_uri())}, {reference}"
    else:
        source = f'path = {json.dumps(str(ROOT / "crates" / crate))}'
    features = ', features = ["northstar"]' if crate == "kwt-engine" else ""
    return f"{crate} = {{ {source}{features} }}"


def game_host(exe, directory, env):
    poll = {"poll": {"token": "tab-a", "request": {}}}
    messages = ["compatibility", {"join": {"token": "tab-a"}}, poll, {"leave": {"token": "tab-a"}}, poll]
    result = subprocess.run(
        [exe], input="".join(json.dumps(m) + "\n" for m in messages), cwd=directory, env=env,
        stdout=subprocess.PIPE, text=True, timeout=30, check=True,
    )
    compatibility, joined, initial, left, closed = (json.loads(line) for line in result.stdout.splitlines())
    opening = initial["Ok"]
    frame = json.loads(opening["snapshot"])
    if (compatibility["Ok"]["interface"] != frame["interface_version"]
            or joined["Ok"] is not None or not opening["resync"] or not opening["control"]["yours"]
            or frame["network_id"] != "native" or [s["id"] for s in frame["sites"]] != [23, 41]
            or left["Ok"] is not None or "Err" not in closed):
        raise RuntimeError("Native game host failed the join and disconnect check")
    print("Native player joined sites 23 and 41 and disconnected", flush=True)


def check(directory, tag=None, revision=None):
    commit = None
    if tag or revision:
        ref = f"refs/tags/{tag}" if tag else revision
        commit = subprocess.check_output(
            ["git", "rev-parse", "--verify", "--end-of-options", f"{ref}^{{commit}}"],
            cwd=ROOT, text=True,
        ).strip()
        print(f"Testing Rust consumers at {commit}", flush=True)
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
    for name, source, crates in EXAMPLES:
        project = directory / name
        (project / "src").mkdir(parents=True)
        main = project / "src/main.rs"
        if commit:
            # The example must come from the same revision as the libraries.
            main.write_bytes(subprocess.check_output(["git", "show", f"{commit}:{source}"], cwd=ROOT))
        else:
            shutil.copyfile(ROOT / source, main)
        dependencies = "\n".join(dependency(crate, tag, commit) for crate in crates)
        (project / "Cargo.toml").write_text(
            f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2024"\n'
            f'[workspace]\n[dependencies]\n{dependencies}\n'
        )
        subprocess.run(["cargo", "build"], cwd=project, env=env, check=True)
        exe = name + (".exe" if os.name == "nt" else "")
        shutil.copy2(target / "debug" / exe, run_dir / exe)
        if name == "game-host":
            game_host(run_dir / exe, run_dir, env)
        else:
            subprocess.run([run_dir / exe], cwd=run_dir, env=env, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--tag", help="Check a local release tag instead of the working tree")
    source.add_argument("--rev", help="Resolve a local Git revision to a commit for a development trial")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as root:
        check(Path(root), args.tag, args.rev)
