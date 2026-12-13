#!/bin/sh
# Run from the repository root with the wasm-bindgen CLI matching Cargo.lock.
set -eu
target=wasm32-unknown-unknown
profile=${1:-wasm-release}
out=${CARGO_TARGET_DIR:-target}
cargo build --locked -p kwt-server --example wasm_network --target "$target" --profile "$profile"
sh tools/network/wasm-bindgen.sh --target no-modules --out-dir "$out/wasm-network" \
    "$out/$target/$profile/examples/wasm_network.wasm"
node tools/network/wasm.mjs "$out/wasm-network"
