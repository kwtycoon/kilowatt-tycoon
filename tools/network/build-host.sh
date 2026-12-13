#!/bin/sh
# Build the authority as a self-contained ES module + binary. No graphical
# assets, host credentials, runtime-specific APIs or network bridge.
set -eu
cd "$(dirname "$0")/../.."
if [ ! -d v2/node_modules/json-schema-to-typescript ]; then
    echo "Install the pinned host build tools with npm ci --prefix v2" >&2
    exit 1
fi
target=wasm32-unknown-unknown
profile=${1:-wasm-release}
out=${CARGO_TARGET_DIR:-target}
mkdir -p "$out"
stage=$(mktemp -d "$out/kwt-host.XXXXXX")
trap 'rm -rf "$stage"' EXIT
cargo tree --locked --no-default-features --features host-protocols --target "$target" \
    --prefix none -e normal > "$stage/dependencies"
if grep -E '^(bevy_(render|gizmos|winit|camera|sprite|ui|audio)|wgpu|reqwest) ' "$stage/dependencies"; then
    echo "Unexpected graphics, audio or transport in the host dependency graph" >&2
    exit 1
fi
cargo build --locked --no-default-features --features host-protocols \
    --example wasm_company --target "$target" --profile "$profile"
package="$stage/kwt-host"
sh tools/network/wasm-bindgen.sh --target web --omit-default-module-path \
    --out-name kwt_host --out-dir "$package" \
    "$out/$target/$profile/examples/wasm_company.wasm"
cat > "$package/package.json" <<'JSON'
{
  "name": "@kwt/host",
  "private": true,
  "license": "GPL-3.0-only",
  "version": "0.0.0",
  "type": "module",
  "main": "./index.mjs",
  "types": "./index.d.mts",
  "exports": {
    ".": { "types": "./index.d.mts", "default": "./index.mjs" },
    "./contract": { "types": "./contract.d.mts", "default": "./contract.mjs" },
    "./schema.json": "./embedding.schema.json",
    "./module.wasm": { "types": "./module.d.ts", "default": "./kwt_host_bg.wasm" },
    "./node": { "types": "./examples/node.d.mts", "node": "./examples/node.mjs" },
    "./serve": { "types": "./examples/serve.d.mts", "node": "./examples/serve.mjs" },
    "./manifest.json": "./manifest.json"
  }
}
JSON
printf 'declare const module: WebAssembly.Module;\nexport default module;\n' > "$package/module.d.ts"
cp tools/network/sdk/*.mjs tools/network/sdk/sdk.d.mts "$package/"
cp LICENSE NOTICE.md "$package/"
cp "$package/index.mjs" "$package/index.d.mts"
mkdir "$package/examples"
cp examples/connected/node.mjs examples/connected/node.d.mts \
    examples/connected/runtime.mjs examples/connected/wasm-host.mjs \
    examples/connected/protocol-routes.mjs examples/connected/protocol-group.mjs examples/connected/protocol-host.mjs examples/connected/serve.mjs \
    examples/connected/online.mjs \
    examples/connected/serve.d.mts examples/connected/native.mjs \
    examples/connected/scenario.mjs examples/connected/dispatch.mjs examples/connected/connect.js "$package/examples/"
node tools/network/release.mjs host "$package"
cp tools/network/host.mjs "$package/smoke.mjs"
node "$package/smoke.mjs"
COPYFILE_DISABLE=1 tar -czf "$stage/kwt-host.tar.gz" -C "$stage" kwt-host
if [ -e "$out/kwt-host" ]; then mv "$out/kwt-host" "$stage/previous"; fi
mv "$package" "$out/kwt-host"
mv "$stage/kwt-host.tar.gz" "$out/kwt-host.tar.gz"
printf 'Host bindings and Wasm written to %s and %s\n' "$out/kwt-host" "$out/kwt-host.tar.gz"
