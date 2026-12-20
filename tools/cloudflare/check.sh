#!/usr/bin/env bash
# Check that each address serves exactly the staged game, and the leaderboard:
#   bash check.sh STAGED URL...
set -euo pipefail
cd "$1"; shift
get() { curl -fsS --retry 5 --retry-all-errors --max-time 300 "$@"; }
status() { curl -sS -o /dev/null -w '%{http_code}' --max-time 60 "$@"; }
engine=$(basename site/kilowatt_tycoon-*_bg.wasm.gz .gz)
for site in "$@"; do
  for ((i = 0; i < 30; i++)); do
    [[ $(curl -fsS --max-time 10 "$site/version.txt" 2> /dev/null) == "$(< site/version.txt)" ]] && break
    sleep 4
  done
  [[ $i -lt 30 ]] || { echo "$site does not serve this release. Is it one of the Worker's domains?" >&2; exit 1; }
  # Compare every byte: no setting on the domain may alter the page or unpack
  # the engine, which the launcher does itself.
  get "$site/" | cmp - site/index.html
  get -H 'Accept-Encoding: gzip' "$site/$engine.gz" | cmp - "site/$engine.gz"
  get --compressed "$site/$engine" | cmp - "large/$engine"
  get "$site/api/leaderboard" | jq -e 'type == "array"' > /dev/null
  [[ $(status --json '{"score":"none"}' "$site/api/leaderboard") == 400 ]]
  [[ $(status "$site/missing.meta") == 404 ]]
  echo "$site serves $(< site/version.txt) with its leaderboard"
done
