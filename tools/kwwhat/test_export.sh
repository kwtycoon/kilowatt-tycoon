#!/usr/bin/env bash
# Test a kwwhat ZIP or a game's messages CSV and optional port registry.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
if command -v python3 >/dev/null && python3 -c 'import duckdb' 2>/dev/null; then
    exec python3 "$here/validate.py" "$@"
fi
if [[ $# -lt 1 || $# -gt 2 ]]; then
    echo "Usage: $0 kwwhat.zip | ocpp_messages.csv [ocpp_ports.csv]" >&2
    exit 2
fi
args=()
files=()
for file in "$@"; do
    [[ -f "$file" ]] || { echo "No such file: $file" >&2; exit 2; }
    path=$(cd "$(dirname "$file")" && pwd)/$(basename "$file")
    dest=/data/input-${#files[@]}
    args+=(-v "$path:$dest:ro")
    files+=("$dest")
done
image=$(docker build -q -f "$here/Dockerfile.dbt" "$here")
docker run --rm --network none -v "$here:/tools:ro" \
    -v "$(cd "$here/../../assets/analytics" && pwd):/assets/analytics:ro" \
    "${args[@]}" "$image" python3 /tools/validate.py "${files[@]}"
