#!/bin/sh
# Build the same company guest used by the two-tab game test, then exercise
# it without a browser. Run from the workspace root.
set -eu
target=wasm32-unknown-unknown
profile=${1:-wasm-release}
out=${CARGO_TARGET_DIR:-target}
cargo build --locked --no-default-features --features company --example wasm_company \
    --target "$target" --profile "$profile"
sh tools/network/wasm-bindgen.sh --target no-modules --out-dir "$out/wasm-company" \
    "$out/$target/$profile/examples/wasm_company.wasm"
node tools/network/company.mjs "$out/wasm-company"
