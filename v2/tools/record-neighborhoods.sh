#!/bin/sh
# Three live photo-mode views per site, captured during one campaign.
set -eu
cd "$(dirname "$0")/../.."
command -v ffmpeg >/dev/null || { echo 'Install ffmpeg to encode a movie.' >&2; exit 1; }
cargo build --locked --features v2 --bin kilowatt_tycoon
mkdir -p v2/captures
frames=$(mktemp -d "$PWD/v2/captures/places.XXXXXX")
cleanup_neighborhood_frames() {
    find "$frames" -type f -name '[0-9][0-9][0-9][0-9][0-9].png' -delete
    if test -f "$frames/movie.mp4"; then unlink "$frames/movie.mp4"; fi
    rmdir "$frames"
}
trap cleanup_neighborhood_frames EXIT
export BEVY_ASSET_ROOT="$PWD" CARGO_MANIFEST_DIR="$PWD" RUST_LOG="${RUST_LOG:-warn}"
log=v2/captures/neighborhoods.log
if ! KW_TOUR_FRAMES="$frames" "${CARGO_TARGET_DIR:-target}/debug/kilowatt_tycoon" \
        --3d --verify-3d --verify-sites --record-neighborhoods >"$log" 2>&1 ||
        ! grep -q '^Verified' "$log" ||
        grep -Eq 'panicked at|ERROR bevy_(render|pbr|asset)|failed to process shader' "$log"; then
    cat "$log" >&2
    exit 1
fi
grep -m1 '^Verified' "$log"
count=$(awk '/^Neighborhood frames / {print $3}' "$log")
test "$count" -gt 0
test -f "$frames/$(printf '%05d' "$((count - 1))").png"
ffmpeg -y -loglevel error -framerate 30 -i "$frames/%05d.png" \
    -c:v libx264 -threads 4 -crf 15 -pix_fmt yuv420p \
    -movflags +faststart "$frames/movie.mp4"
mv "$frames/movie.mp4" v2/captures/neighborhoods.mp4
echo 'Wrote v2/captures/neighborhoods.mp4'
