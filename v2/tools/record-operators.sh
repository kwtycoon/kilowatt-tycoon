#!/bin/sh
# Capture the operator picker, turntables, detail views and in-world greetings.
set -eu
cd "$(dirname "$0")/../.."
command -v ffmpeg >/dev/null || { echo 'Install ffmpeg to encode a movie.' >&2; exit 1; }
cargo build --locked --features v2 --bin kilowatt_tycoon
mkdir -p v2/captures
stage=$(mktemp -d "$PWD/v2/captures/operators.XXXXXX")
cleanup_operator_frames() {
    for section in operators host; do
        if test -d "$stage/$section"; then
            find "$stage/$section" -type f -name '[0-9][0-9][0-9][0-9][0-9].png' -delete
            rmdir "$stage/$section"
        fi
    done
    if test -f "$stage/movie.mp4"; then unlink "$stage/movie.mp4"; fi
    rmdir "$stage"
}
trap cleanup_operator_frames EXIT
export BEVY_ASSET_ROOT="$PWD" CARGO_MANIFEST_DIR="$PWD" RUST_LOG="${RUST_LOG:-warn}"
for section in operators host; do
    KW_TOUR_FRAMES="$stage/$section" "${CARGO_TARGET_DIR:-target}/debug/kilowatt_tycoon" --3d --verify-3d "--verify-$section"
done
test -f "$stage/operators/00568.png"
test -f "$stage/host/00481.png"
ffmpeg -y -loglevel error -framerate 30 -i "$stage/operators/%05d.png" \
    -framerate 30 -i "$stage/host/%05d.png" \
    -filter_complex '[0:v][1:v]concat=n=2:v=1:a=0[out]' -map '[out]' \
    -c:v libx264 -threads 4 -crf 15 -pix_fmt yuv420p -movflags +faststart "$stage/movie.mp4"
mv "$stage/movie.mp4" v2/captures/operators.mp4
echo 'Wrote v2/captures/operators.mp4'
