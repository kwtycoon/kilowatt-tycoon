#!/bin/sh
# Optional live peer gate. Neither peer is a dependency of the SDK or game.
set -eu
case "$*" in
  ""|"--emsp-only"|"--browser chromium"|"--browser firefox") ;;
  *) echo "usage: sh tools/network/interop/run.sh [--emsp-only|--browser chromium|firefox]" >&2; exit 2 ;;
esac
cd "$(dirname "$0")/../../.."
checks="$PWD/tools/network/interop"
out=$(cd "${CARGO_TARGET_DIR:-target}" && pwd)
interop="${KWT_INTEROP_TARGET:-$out/interop}"
archive="$out/kwt-host.tar.gz"
work=$(mktemp -d "${TMPDIR:-/tmp}/kwt-interop.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
# Only the combined peer gate can touch paired release evidence.
if [ "${1:-}" != --emsp-only ]; then
  node tools/network/release.mjs verify "$out"
  rm -f "$out/kwt-interop.json"
  cp "$out/kwt-web-release.json" "$work/input.json"
fi
browser=${2:-}
# Carry a directory-specific Rust toolchain to the isolated test project.
if command -v rustup >/dev/null; then
  RUSTUP_TOOLCHAIN=$(rustup show active-toolchain | cut -d' ' -f1)
  export RUSTUP_TOOLCHAIN
fi
cd "$work"
umask 077

# Keep the two external runtimes out of the game workspace. Test only the
# installed package, with no checkout paths on the JS module search path.
printf '%s\n' '{"private":true,"type":"module"}' > package.json
npm install --offline --ignore-scripts --no-audit --no-fund --no-save "$archive"
cp "$checks"/*.mjs "$checks"/csms.py "$checks"/emsp.rs "$checks"/Cargo.toml .

cargo build --quiet --target-dir "$interop" --bin emsp

# Both HTTPS servers use ephemeral loopback-only test certificates.
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
  -keyout ca.key -out ca.pem -days 1 -subj /CN=InteropRoot \
  -addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign
openssl req -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
  -keyout key.pem -out server.csr -subj /CN=localhost
printf '%s\n' 'subjectAltName=IP:127.0.0.1' 'basicConstraints=critical,CA:FALSE' \
  'extendedKeyUsage=serverAuth' >extensions.conf
openssl x509 -req -in server.csr -CA ca.pem -CAkey ca.key -CAcreateserial \
  -days 1 -out cert.pem -extfile extensions.conf

date -u '+%F UTC'
openssl dgst -sha256 "$archive"
kit=$(cargo tree --locked --prefix none --depth 1 -p kwt-interop-emsp | awk '$1 == "ocpi-kit" {sub(/^v/, "", $2); print $2}')
test -n "$kit"
echo "ocpi-kit $kit"
node --test-reporter=tap --test-reporter-destination=stdout \
  --test-reporter=tap --test-reporter-destination=emsp.tap \
  emsp-test.mjs "$interop/debug/emsp"
if [ "${1:-}" = --emsp-only ]; then exit 0; fi

csms=3f3240c505df906867833ba63fd0fb28fba9ade8
git init -q everest
git -C everest fetch -q --depth 1 https://github.com/EVerest/ocpp-csms.git "$csms"
git -C everest checkout -q --detach "$csms"
git -C everest submodule update -q --init --depth 1 Josev
uv venv --quiet --python 3.12 ev
uv pip install --quiet --python ev/bin/python -r everest/requirements.txt \
  'websockets==13.1' 'marshmallow==3.26.2' 'environs==14.6.0'
if [ "$#" -eq 0 ]; then
  node test.mjs ev/bin/python everest "$interop/debug/emsp"
else
  export KWT_BROWSER="$2"
  set -- node test.mjs ev/bin/python everest "$interop/debug/emsp" \
    "$out/kwt-game-web" "$checks/../../../v2/tests/interop-3d.mjs"
  if [ "$(uname)" = Linux ] && [ -z "${DISPLAY:-}" ]; then
    export LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS="${LP_NUM_THREADS:-3}"
    set -- xvfb-run -a "$@"
  fi
  "$@"
fi
git -C everest diff --quiet HEAD --ignore-submodules=untracked
node "$checks/../release.mjs" record-peers "$out" "$work" "$kit" ${browser:+"$browser"}
