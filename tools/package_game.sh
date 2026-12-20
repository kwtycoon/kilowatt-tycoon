#!/bin/sh
# Build the regular game once and package its complete Trunk output.
set -eu
cd "$(dirname "$0")/.."
out=${CARGO_TARGET_DIR:-target}
stage="$out/kwt-game-web"
bundle="$out/kwt-game-web.tar.gz"
mkdir -p "$out"
# Trunk expects a boolean even when the shell supplies NO_COLOR=1.
if [ -n "${NO_COLOR:-}" ]; then export NO_COLOR=true; fi
trunk build --locked --release --dist "$stage"
test -f "$stage/index.html"
test -d "$stage/assets"
test -d "$stage/v2/art"
for file in LICENSE NOTICE.md assets/sounds/README.md assets/analytics/kwwhat.sql \
    assets/ui/fonts/OFL.txt v2/art/OFL.txt v2/art/icons/LICENSE v2/art/vehicles/README.md; do
    cmp "$file" "$stage/$file"
done
# The entry point and its hashed files always travel together.
trap 'rm -f "$bundle.tmp"' EXIT
COPYFILE_DISABLE=1 tar -czf "$bundle.tmp" -C "$stage" .
mv "$bundle.tmp" "$bundle"
printf 'Game bundle written to %s\n' "$bundle"
