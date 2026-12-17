#!/bin/sh
# In-engine 30 fps capture. The game is muted and saves are disabled.
# Post-production uses local audio only. See v2/DIRTWORKS.md for the scored cut.
# Usage: sh v2/tools/record-dirtworks.sh [--uhd] [--samples 1..8] [out]
# Supply KW_GAME for an already built native binary. With no override
# build the same muted development profile as cargo v2-dev.
set -eu
cd "$(dirname "$0")/../.."
for tool in ffmpeg ffprobe node; do
    command -v "$tool" >/dev/null || { echo "$tool is required" >&2; exit 1; }
done
export KW_FILM_UHD=${KW_FILM_UHD:-0} KW_FILM_SAMPLES=${KW_FILM_SAMPLES:-1}
while [ "$#" -gt 0 ]; do
    case "$1" in
        --uhd) KW_FILM_UHD=1 ;;
        --samples) shift; KW_FILM_SAMPLES=${1:?missing sample count} ;;
        -*) echo "Unknown option $1" >&2; exit 2 ;;
        *) break ;;
    esac
    shift
done
if [ "$#" -gt 1 ]; then echo "Provide one output directory" >&2; exit 2; fi
case "$KW_FILM_UHD" in
    0) size=1920x1080; suffix= ;;
    1) size=3840x2160; suffix=-4k ;;
    *) echo "KW_FILM_UHD must be 0 or 1" >&2; exit 2 ;;
esac
case "$KW_FILM_SAMPLES" in
    [1-8]) ;;
    *) echo "Choose 1 to 8 samples per frame" >&2; exit 2 ;;
esac
locale=${KW_FILM_LOCALE:-en}
case "$locale" in
    en|fr-CA) ;;
    *) echo "Choose en or fr-CA for KW_FILM_LOCALE" >&2; exit 2 ;;
esac
# Check the offline mixing and graphics dependencies before rendering 900 frames.
node --input-type=module -e "import './v2/tools/dirtworks-card.mjs'"
if [ "${KW_FILM_VOICE:-}" = elevenlabs ]; then
    for stem in "ant-$locale.wav" "tag-$locale.mp3"; do
        test -s ".local-audio/dirtworks/$stem" || {
            echo "Missing local take $stem. See v2/DIRTWORKS.md." >&2
            exit 1
        }
    done
fi
n=$KW_FILM_SAMPLES
# Integrate only the subframes for this shutter interval. Never blend
# across an edit, and never ask FFmpeg to interpolate the action.
shutter=
if [ "$n" -gt 1 ]; then
    shutter="tmix=frames=$n,select='eq(mod(n+1,$n),0)',setpts=N/(30*TB),"
fi
out=${1:-"$PWD/v2/captures/dirtworks"}
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${KW_GAME:-}" ]; then
    cargo build --locked --features v2 --bin kilowatt_tycoon --config .cargo/v2-fast.toml
    KW_GAME="${CARGO_TARGET_DIR:-target}/debug/kilowatt_tycoon"
fi
test -x "$KW_GAME"
dir=$(mktemp -d "$out/.record.XXXXXX")
tidy() {
    if [ -n "${encoder:-}" ]; then
        kill "$encoder" 2>/dev/null || true
        wait "$encoder" 2>/dev/null || true
    fi
    for f in "$dir"/*; do
        if [ -f "$f" ] || [ -p "$f" ]; then unlink "$f"; fi
    done
    rmdir "$dir"
}
trap tidy EXIT
trap 'exit 1' INT TERM
export KW_NO_SAVE=1 KW_VIDEO_PIPE=1 KW_TOUR_FRAMES="$dir" KW_MUTE=1
export BEVY_ASSET_ROOT="$PWD" CARGO_MANIFEST_DIR="$PWD" RUST_LOG="${RUST_LOG:-warn}"
unset KW_CONNECTOR_AUDIO
# Parse the whole capture and handoff together, before the long render.
record_take() {
    mkfifo "$dir/video.pipe"
    ffmpeg -nostdin -loglevel error -f rawvideo -pix_fmt rgb24 -s "$size" \
        -framerate $((30 * n)) -i "$dir/video.pipe" -an -filter_threads 3 \
        -vf "${shutter}scale=out_color_matrix=bt709" -r 30 \
        -colorspace bt709 -color_primaries bt709 -color_trc bt709 \
        -c:v libx264 -threads 3 -preset veryfast -crf 13 -pix_fmt yuv420p -movflags +faststart "$dir/clean.mp4" &
    encoder=$!
    if ! "$KW_GAME" --3d --mute --verify-3d --verify-dirtworks-film > "$dir/game.log"; then
        cat "$dir/game.log" >&2
        exit 1
    fi
    cat "$dir/game.log"
    grep -q '^Verified Dirtworks rehearsal, .*900 movie frames' "$dir/game.log"
    wait "$encoder"
    encoder=
    test "$(ffprobe -v error -select_streams v -show_entries stream=nb_frames -of csv=p=0 "$dir/clean.mp4")" = 900
    test "$(ffprobe -v error -select_streams v -show_entries stream=width,height -of csv=p=0:s=x "$dir/clean.mp4")" = "$size"
    mv "$dir/clean.mp4" "$out/dirtworks-clean$suffix.mp4"
    node v2/tools/dirtworks-cut.mjs "$out"
}
record_take
