#!/usr/bin/env bash
# Check the canonical game and leaderboard, plus all production redirects:
#   bash check.sh STAGED URL...
set -euo pipefail
cd "$1"; shift

fail() {
  local prefix=
  if [[ ${GITHUB_ACTIONS:-} == true ]]; then prefix='::error::'; fi
  echo "${prefix}$site failed $1 for $(< site/version.txt)" >&2
  exit 1
}

# A version can reach an edge before its files do. Retry a whole probe so
# a partial transfer and its replacement never share the same cmp or jq.
verify() {
  local label=$1 delay
  shift
  for delay in 0 2 4 8 16 32; do
    if ((delay)); then
      echo "Retrying $label on $site in ${delay}s" >&2
      sleep "$delay"
    fi
    if "$@"; then return 0; fi
  done
  fail "$label"
}

matches() {
  local file=$1
  shift
  curl -fsS --max-time 300 "$@" | cmp - "$file"
}

list_scores() {
  curl -fsS --max-time 60 "$site/api/leaderboard" | jq -e 'type == "array"' > /dev/null
}

status() {
  local expected=$1 code
  shift
  code=$(curl -sS -o /dev/null -w '%{http_code}' --max-time 60 "$@") || return 1
  if [[ $expected == 400 && $code == 2?? ]]; then fail "invalid score accepted (HTTP $code)"; fi
  [[ $code == "$expected" ]] || { echo "Expected HTTP $expected, received $code" >&2; return 1; }
}

redirects() {
  local from=$1 path=$2 result
  result=$(curl -sS --max-time 30 -o /dev/null -w '%{http_code} %{redirect_url}' "$from$path") || return 1
  [[ $result == "308 $site$path" ]] || { echo "Unexpected redirect from $from$path: $result" >&2; return 1; }
}

engine=$(basename site/kilowatt_tycoon-*_bg.wasm.gz .gz)
for site in "$@"; do
  for ((i = 0; i < 30; i++)); do
    [[ $(curl -fsS --max-time 10 "$site/version.txt" 2> /dev/null) == "$(< site/version.txt)" ]] && break
    sleep 4
  done
  [[ $i -lt 30 ]] || fail "version check"
  # Compare every byte: no setting on the domain may alter the page or unpack
  # the engine, which the launcher does itself.
  verify launcher matches site/index.html "$site/"
  verify "packed engine" matches "site/$engine.gz" -H 'Accept-Encoding: gzip' "$site/$engine.gz"
  verify "unpacked engine" matches "large/$engine" --compressed "$site/$engine"
  verify leaderboard list_scores
  verify "invalid score" status 400 --json '{"score":"none"}' "$site/api/leaderboard"
  verify "missing asset" status 404 "$site/missing.meta"
  if [[ $site == https://kwtycoon.com ]]; then
    for origin in http://kwtycoon.com http://www.kwtycoon.com https://www.kwtycoon.com; do
      verify "$origin landing redirect" redirects "$origin" '/?view=2d&mute=1'
      verify "$origin asset redirect" redirects "$origin" /version.txt
    done
  fi
  echo "$site serves $(< site/version.txt) with its leaderboard"
done
