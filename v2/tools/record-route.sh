#!/bin/sh
# Record live visits or the interactive maintenance demo.
# Usage: v2/tools/record-route.sh [driver|parking|marina|marina-rescue|theft|prevention|work-order|cut|hero|mallard|people|garage|garage-rack|garage-cart|connectors|inspection|jam|jam-guard|jam-tech|jam-overview]
set -eu
cd "$(dirname "$0")/../.."
command -v ffmpeg >/dev/null || { echo 'Install ffmpeg to encode a movie.' >&2; exit 1; }
movie=${1:-driver}
case "$movie" in
    driver) set -- --verify-traffic ;;
    parking) set -- --verify-traffic --photo-visit ;;
    marina) set -- --verify-marina ;;
    hero) set -- --verify-hero ;;
    theft|prevention|work-order) set -- --verify-hero "--film-$movie" ;;
    cut) set -- --verify-hero --film-cut ;;
    mallard) set -- --verify-mallard ;;
    connectors) set -- --verify-connectors ;;
    inspection) set -- --verify-wear ;;
    marina-rescue|people|garage|garage-rack|garage-cart|jam-tech|jam-overview) set -- "--verify-$movie" ;;
    jam|jam-guard)
        set -- "--verify-$movie"
        # Keep the default Doc recording when comparing the other operators.
        case "${KW_HERO:-}" in
            ant|mallard) movie="$movie-$KW_HERO" ;;
        esac
        ;;
    *) echo 'Choose driver, parking, marina, marina-rescue, theft, prevention, work-order, cut, hero, mallard, people, garage, garage-rack, garage-cart, connectors, inspection, jam, jam-guard, jam-tech or jam-overview.' >&2; exit 2 ;;
esac
mkdir -p v2/captures
frames=$(mktemp -d "$PWD/v2/captures/route.XXXXXX")
cleanup_route_frames() {
    if [ -n "${encoder:-}" ]; then
        kill "$encoder" 2>/dev/null || true
        wait "$encoder" 2>/dev/null || true
    fi
    for item in video.pipe video.mp4 movie.mp4 lead.pcm play.log; do
        if [ -e "$frames/$item" ]; then unlink "$frames/$item"; fi
    done
    rmdir "$frames"
}
trap cleanup_route_frames EXIT
export RUST_LOG="${RUST_LOG:-warn}"
export KW_CONNECTOR_AUDIO=1 KW_VIDEO_PIPE=1
# Stream the 1080p render instead of filling the checkout with thousands
# of transient PNGs. Keep the last successful movie until both tracks pass.
mkfifo "$frames/video.pipe"
ffmpeg -nostdin -y -loglevel error -f rawvideo -pix_fmt rgb24 -s 1920x1080 \
    -framerate 30 -i "$frames/video.pipe" -an -vf scale=out_color_matrix=bt709 \
    -colorspace bt709 -color_primaries bt709 -color_trc bt709 \
    -c:v libx264 -threads 3 -crf 16 -pix_fmt yuv420p "$frames/video.mp4" &
encoder=$!
# Closing a window can produce a zero exit code before the last visitor
# leaves. Require the actual game check before replacing a complete movie.
run_route() {
    case "$movie" in
        driver|parking) KW_ROUTE_FRAMES="$frames" cargo v2 --verify-3d "$@" ;;
        *) KW_TOUR_FRAMES="$frames" cargo v2 --verify-3d "$@" ;;
    esac
}
if ! run_route "$@" >"$frames/play.log" || ! grep -q '^Verified ' "$frames/play.log"; then
    cat "$frames/play.log" >&2
    echo "The $movie playthrough ended early. Previous recording preserved." >&2
    exit 1
fi
cat "$frames/play.log"
wait "$encoder"
encoder=
test -s "$frames/video.mp4"
if [ "$movie" = mallard ] || [ "$movie" = people ] || [ "$movie" = work-order ]; then
    # No charging audio during this portrait. Omit the silent track.
    ffmpeg -nostdin -y -loglevel error -i "$frames/video.mp4" \
        -c:v copy -an -movflags +faststart "$frames/movie.mp4"
else
    test -s "$frames/lead.pcm"
    ffmpeg -nostdin -y -loglevel error -i "$frames/video.mp4" \
        -f s16le -ar 48000 -ac 1 -i "$frames/lead.pcm" \
        -c:a aac -b:a 160k \
        -c:v copy \
        -movflags +faststart "$frames/movie.mp4"
fi
mv "$frames/movie.mp4" "v2/captures/$movie.mp4"
echo "Wrote v2/captures/$movie.mp4"
