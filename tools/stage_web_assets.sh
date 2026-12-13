#!/bin/sh
# Mirror the runtime kw:// paths only. In particular, never publish v2's
# source tree, node_modules, or playtest recordings.
set -eu
stage=${TRUNK_STAGING_DIR:?Run this hook through Trunk}
# Only a local debug preview may skip model simplification and compression.
preview=false
if [ "${TRUNK_PROFILE:-}" = debug ] && [ "${KWT_WEB_PREVIEW:-}" = 1 ]; then
    preview=true
fi
cp LICENSE NOTICE.md "$stage/"
find "$stage/assets" \( -name 'asset_preview.html' -o -name '*.tiled-session' -o -name '*.tiled-project' -o -name '*.svg' -o -name '*.hash' -o -name '.DS_Store' \) -delete

# Both views use the launch screen. Keep it independent of the 3D asset path.
mkdir -p "$stage/assets/ui/icons"
for icon in layers zap prev next warning mute sound; do
    cp "v2/art/icons/$icon.png" "$stage/assets/ui/icons/launch_$icon.png"
done

mkdir -p "$stage/v2/art" "$stage/v2/live/locations"
cp v2/art/Lato-Bold.ttf v2/art/OFL.txt v2/art/contact.png v2/art/sign.png \
    v2/art/vehicle-*.png "$stage/v2/art/"
for folder in v2/art/*/; do
    mkdir -p "$stage/$folder"
    # Gait tracks, letter meshes and vehicle AO are embedded in the binary.
    set --
    for file in "$folder"*; do
        case "$file" in
            *.glb|*.png|*.jpg|*.ktx2|*.wesl|*/LICENSE|*/README.md)
                set -- "$@" "$file" ;;
        esac
    done
    if [ "$#" -gt 0 ]; then cp "$@" "$stage/$folder"; fi
done
cp v2/live/locations/*.jpg "$stage/v2/live/locations/"

# Keep Trunk usable without the optional Node art tools on a Rust-only
# checkout. Release CI installs the pinned dependencies before staging.
boot=
station=
full=
if command -v node >/dev/null && node -e 'process.exit(Number(process.versions.node.split(".")[0]) >= 20 ? 0 : 1)'; then
    if [ "$preview" = true ]; then
        echo "Local preview uses original models without gzip." >&2
    elif [ -d v2/node_modules/@gltf-transform/functions ]; then
        # Preserve the same logical paths for both qualities. Only copy
        # staged runtime assets, before any LOD or pack generation.
        full=full
        mkdir -p "$stage/$full"
        cp -R "$stage/v2" "$stage/$full/"
        node v2/tools/web-assets.mjs
    else
        echo "Using full-size models. Run npm ci --prefix v2 for browser LODs." >&2
    fi
    boot=$(node tools/pack_web.mjs)
    station=$(node tools/pack_web.mjs station)
fi

# Static hosts may serve .wasm and .glb without transfer compression.
# Keep plain files for browsers without streaming gzip and for failed fetches.
engine=$(wc -c "$stage"/*.wasm | awk 'END { print $1 }')
packed=
if [ "$preview" = false ] && command -v gzip >/dev/null; then
    for file in "$stage"/*.wasm "$stage"/v2/art/*/*.glb; do
        gzip -n -6 -c "$file" > "$file.gz"
    done
    if [ -n "$full" ]; then
        for file in "$stage/$full"/v2/art/*/*.glb; do
            gzip -n -6 -c "$file" > "$file.gz"
        done
    fi
    for pack in "$boot" "$station"; do
        if [ -n "$pack" ]; then gzip -n -6 -c "$stage/$pack" > "$stage/$pack.gz"; fi
    done
    packed=gzip
fi

# An older cached launcher must never be paired with different bindings.
audio=$(cksum < "$stage/assets/js/audio.js" | awk '{print $1}')
launcher=$(cksum < "$stage/assets/js/launch.js" | awk '{print $1}')
style=$(cksum < "$stage/assets/css/launch.css" | awk '{print $1}')
sed -e "s/data-engine-bytes=\"0\"/data-engine-bytes=\"$engine\"/" \
    -e "s/data-packed=\"\"/data-packed=\"$packed\"/" \
    -e "s|id=\"game-launch\"|id=\"game-launch\" data-boot=\"$boot\" data-station=\"$station\" data-full=\"$full\"|" \
    -e "s|assets/js/audio.js|assets/js/audio.js?v=$audio|" \
    -e "s|assets/js/launch.js|assets/js/launch.js?v=$launcher|" \
    -e "s|assets/css/launch.css|assets/css/launch.css?v=$style|" \
    "$stage/index.html" > "$stage/index.html.tmp"
mv "$stage/index.html.tmp" "$stage/index.html"
