#!/bin/sh
# Verify a fixed pair. Rebuilding here would invalidate the peer evidence.
set -eu
# Verification must never regenerate the tracked contract or accept a stale SDK.
unset KWT_WRITE_SCHEMA
cd "$(dirname "$0")/../.."
out=${CARGO_TARGET_DIR:-target}
if [ ! -f "$out/kwt-web-release.json" ]; then
  echo "Missing game and host in $out. Run make web first." >&2
  exit 1
fi
out=$(cd "$out" && pwd)
export CARGO_TARGET_DIR="$out"
work=$(mktemp -d "${TMPDIR:-/tmp}/kwt-release.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cp "$out/kwt-web-release.json" "$work/pair.json"

echo 'Independent protocol evidence'
node tools/network/release.mjs verify-peers "$out"

echo 'Installed SDK, contract and runtime'
cmp spec/embedding.schema.json "$out/kwt-host/embedding.schema.json" || {
  echo 'The source and packaged SDK describe different contracts. Use the matching checkout.' >&2
  exit 1
}
sh tools/network/test-package.sh
if [ "$(uname)" = Linux ]; then
  python3 tools/network/workerd/test.py --report "$out/workerd-report.json"
else
  echo 'Outstanding on Linux: workerd cold start and checkpoint recovery.'
fi

echo 'Assets, source and headless integrations'
python3 tools/validate_manifest.py
npm test --prefix v2
npm run check --prefix tests/e2e
native=${KWT_NATIVE_TARGET_DIR:-$out}
(
  export CARGO_TARGET_DIR="$native"
  # Keep the local build settings so the full test suite can reuse Bevy.
  cargo fmt --all -- --check
  cargo clippy --locked \
    --workspace --all-features --all-targets --no-deps -- -D warnings
  cargo test --locked --workspace --all-features
  # Only this example needs to match the CI game_host dependency settings.
  cargo build --locked -p kwt-company --example game_host --config 'profile.dev.package."*".opt-level=0'
  cargo build --locked -p kwt-server
  for sites in 1 2 10; do
    "$native/debug/kwt-server" replay "$sites" 120 0
  done
  python3 tools/network/test_rust_consumers.py
  KWT_BINARY="$native/debug/kwt-server" python3 -m unittest discover -s tools/network
  export KWT_OCPP_FIXTURES="$work/fixtures.jsonl" KWT_OCPP_SAMPLES="$work/samples.jsonl"
  python3 tools/network/protocol_schemas.py prepare "$KWT_OCPP_FIXTURES"
  cargo test --locked -p kwt-ocpp --test roundtrip
  python3 tools/network/protocol_schemas.py verify "$KWT_OCPP_SAMPLES"
  # Workspace Clippy skips the WASI guest. Needs a JDK and wasm32-wasip1.
  cargo clippy --locked --no-default-features --features host-protocols \
    --example wasi_company --target wasm32-wasip1 -- -D warnings
  sh sdk/java/check.sh
)

echo 'Production game with installed Wasm and native Rust hosts'
python3 tools/network/check_game.py --native-host "$native/debug/examples/game_host"
echo 'Phone and tablet controls on the same release pair'
python3 tools/network/check_game.py --mobile
cmp "$work/pair.json" "$out/kwt-web-release.json"
node tools/network/release.mjs verify-peers "$out"
echo 'Local release checks passed for this pair.'
echo 'Separate checks: remaining CI jobs, native OS matrix, real GPUs and mobile devices,'
echo 'manual HUD review, extended trials and release candidate sign-off.'
