#!/bin/sh
# Match the schema version in Cargo.lock, even with an older CLI on PATH.
# Reuse Trunk's binary or install into the build directory, never globally.
set -eu
crate=$(cargo tree --locked --target wasm32-unknown-unknown -p wasm-bindgen --depth 0)
version=$(printf '%s\n' "$crate" | awk 'NR == 1 { sub(/^v/, "", $2); print $2 }')
test -n "$version"
root="${CARGO_TARGET_DIR:-target}/kwt-tools/wasm-bindgen-$version"
for cli in "${WASM_BINDGEN:-wasm-bindgen}" "$root/bin/wasm-bindgen" \
    "${XDG_CACHE_HOME:-$HOME/.cache}/trunk/wasm-bindgen-$version/wasm-bindgen" \
    "$HOME/Library/Caches/dev.trunkrs.trunk/wasm-bindgen-$version/wasm-bindgen"
do
    if [ "$("$cli" --version 2>/dev/null || true)" = "wasm-bindgen $version" ]; then
        exec "$cli" "$@"
    fi
done
cargo install --locked wasm-bindgen-cli --version "=$version" --root "$root"
exec "$root/bin/wasm-bindgen" "$@"
