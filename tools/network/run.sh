#!/bin/sh
# Run from a source checkout. Keep the adapter environment outside the game.
set -eu
cd "$(dirname "$0")/../.."
python=${PYTHON:-python3}
"$python" -c 'import sys; sys.exit(0 if sys.version_info >= (3,11) else "Python 3.11+ required")'
target=${CARGO_TARGET_DIR:-target}
venv="$target/kwt-network-venv"
if [ ! -x "$venv/bin/python" ]; then
    "$python" -m venv "$venv"
fi
if ! cmp -s tools/network/requirements.txt "$venv/installed.txt"; then
    "$venv/bin/python" -m pip install -r tools/network/requirements.txt
    cp tools/network/requirements.txt "$venv/installed.txt"
fi
cargo build --locked --release --features headless --example network
if [ "${1:-}" = "--demo" ]; then
    exec "$venv/bin/python" tools/network/combined.py --binary "$target/release/examples/network" "$@"
fi
exec "$venv/bin/python" tools/network/server.py --binary "$target/release/examples/network" "$@"
