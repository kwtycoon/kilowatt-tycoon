#!/bin/sh
# Mirror the runtime kw:// paths only. In particular, never publish v2's
# source tree, node_modules, prototype build, or playtest recordings.
set -eu
stage=${TRUNK_STAGING_DIR:?Run this hook through Trunk}
find "$stage/assets" \( -name '*.svg' -o -name '*.hash' \) -delete

# Both views use the launch screen. Keep it independent of the 3D asset path.
mkdir -p "$stage/assets/ui/icons"
for icon in layers zap prev next warning; do
    cp "v2/art/icons/$icon.png" "$stage/assets/ui/icons/launch_$icon.png"
done

mkdir -p "$stage/v2/art" "$stage/v2/live/locations"
cp v2/art/Lato-Bold.ttf v2/art/OFL.txt v2/art/contact.png v2/art/sign.png \
    v2/art/vehicle-*.png "$stage/v2/art/"
for folder in v2/art/*/; do
    mkdir -p "$stage/$folder"
    # Gait tracks, letter meshes and vehicle AO are embedded in the binary.
    for file in "$folder"*; do
        case "$file" in
            *.glb|*.png|*.jpg|*.ktx2|*.wgsl|*/LICENSE|*/README.md)
                cp "$file" "$stage/$folder" ;;
        esac
    done
done
cp v2/live/locations/*.jpg "$stage/v2/live/locations/"

# Fetch streams expose decoded bytes. Content-Length on Pages is the gzip
# size, so take the engine and model totals from this build before serving.
engine=$(wc -c "$stage"/*.wasm | awk 'END { print $1 }')
models=$(wc -c "$stage"/v2/art/*/*.glb | awk 'END { print $1 }')
sed -e "s/data-engine-bytes=\"0\"/data-engine-bytes=\"$engine\"/" \
    -e "s/data-model-bytes=\"0\"/data-model-bytes=\"$models\"/" \
    "$stage/index.html" > "$stage/index.html.tmp"
mv "$stage/index.html.tmp" "$stage/index.html"
