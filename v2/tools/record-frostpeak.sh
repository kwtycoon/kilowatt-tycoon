#!/bin/sh
# Record a disposable, muted company with the native renderer. Send
# subframes straight to the encoder instead of writing thousands of PNGs.
set -eu
cd "$(dirname "$0")/../.."
export KW_FILM_SAMPLES=${KW_FILM_SAMPLES:-2} KW_FILM_UHD=${KW_FILM_UHD:-0}
lang=${KW_FILM_LOCALE:-en}
out=v2/captures/frostpeak
mode=takeoff
frames=330
clean=no
studio=no
tag=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --film) mode=film; frames=900 ;;
        --extended) tag=--frostpeak-tag ;;
        --uhd) KW_FILM_UHD=1 ;;
        --samples) shift; KW_FILM_SAMPLES=${1:?missing subframe count} ;;
        --locale) shift; lang=${1:?missing locale} ;;
        --studio) studio=yes ;;
        --clean) clean=yes ;;
        --out) shift; out=${1:?missing output directory} ;;
        *) echo "Unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
case "$KW_FILM_SAMPLES" in [1-8]) ;; *) echo 'Use 1 to 8 samples.' >&2; exit 2 ;; esac
case "$KW_FILM_UHD" in
    0) size=1920x1080; suffix= ;;
    1) size=3840x2160; suffix=-4k ;;
    *) echo 'Use 0 or 1 for KW_FILM_UHD.' >&2; exit 2 ;;
esac
case "$lang" in en|fr-CA) ;; *) echo 'Use en or fr-CA.' >&2; exit 2 ;; esac
if [ -n "$tag" ]; then
    frames=$((frames+90))
    suffix="-extended$suffix"
    studio=yes
fi
for tool in ffmpeg ffprobe mkfifo; do command -v "$tool" >/dev/null; done
if [ "$clean" = no ]; then
    "${PYTHON:-python3}" -c 'import scipy, soundfile, pyloudnorm'
    if [ "$studio" = yes ]; then
        test -r ".local-audio/frostpeak/mallard-$lang.wav" || {
            echo "Missing studio audio. See v2/FROSTPEAK.md to prepare a local mix." >&2
            exit 1
        }
        "${PYTHON:-python3}" tools/audio/frostpeak_record.py campaign band foley
    fi
    node --input-type=module -e "import './v2/tools/frostpeak-cut.mjs'"
fi
if [ -z "${KW_GAME:-}" ]; then
    cargo build --locked --features v2 --bin kilowatt_tycoon --config .cargo/v2-fast.toml
    KW_GAME="${CARGO_TARGET_DIR:-target}/debug/kilowatt_tycoon"
fi
test -x "$KW_GAME"
mkdir -p "$out"
out=$(cd "$out" && pwd)
dir=$(mktemp -d "$out/.take.XXXXXX")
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
export BEVY_ASSET_ROOT="$PWD" CARGO_MANIFEST_DIR="$PWD" RUST_LOG="${RUST_LOG:-warn}"
export KW_MUTE=1 KW_NO_SAVE=1 KW_FROSTPEAK_FRAMES="$dir" KW_VIDEO_PIPE=1
unset KW_CONNECTOR_AUDIO
mkfifo "$dir/video.pipe"
n=$KW_FILM_SAMPLES
shutter=
if [ "$n" -gt 1 ]; then
    shutter="tmix=frames=$n,select='eq(mod(n+1,$n),0)',setpts=N/(30*TB),"
fi
ffmpeg -nostdin -loglevel error -f rawvideo -pix_fmt rgb24 -s "$size" \
    -framerate $((30*n)) -i "$dir/video.pipe" -an -filter_threads 3 \
    -vf "${shutter}scale=out_color_matrix=bt709" -r 30 \
    -colorspace bt709 -color_primaries bt709 -color_trc bt709 \
    -c:v libx264 -threads 3 -preset veryfast -crf 13 -pix_fmt yuv420p \
    -movflags +faststart "$dir/camera.mp4" &
encoder=$!
if ! "$KW_GAME" --3d --mute --verify-3d "--verify-frostpeak-$mode" "--lang=$lang" $tag > "$dir/game.log"; then
    cat "$dir/game.log" >&2
    exit 1
fi
cat "$dir/game.log"
grep -q "^Verified Frostpeak .* $frames frames" "$dir/game.log" || {
    echo "Renderer did not confirm $frames frames for $mode." >&2
    exit 1
}
wait "$encoder"
encoder=
video=$(ffprobe -v error -select_streams v:0 -show_entries stream=width,height,avg_frame_rate,nb_frames \
    -of csv=p=0:s=x "$dir/camera.mp4")
if [ "$video" != "${size}x30/1x$frames" ]; then
    echo "Expected $frames frames of $size at 30 fps. Encoder reported $video." >&2
    exit 1
fi
movie="$out/frostpeak-$mode-$lang$suffix"
mv "$dir/camera.mp4" "$movie-clean.mp4"
if [ "$clean" = no ]; then
    set -- "$movie-clean.mp4"
    if [ "$studio" = yes ]; then set -- "$@" --studio; fi
    node v2/tools/frostpeak-cut.mjs "$@"
fi
