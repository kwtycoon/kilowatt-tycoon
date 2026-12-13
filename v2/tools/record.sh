#!/bin/sh
# Run from anywhere. With no arguments, film 18 seconds of the station.
set -eu
cd "$(dirname "$0")/../.."
command -v ffmpeg >/dev/null || { echo 'Install ffmpeg to encode a movie.' >&2; exit 1; }
mkdir -p v2/captures
frames=$(mktemp -d v2/captures/record.XXXXXX)
trap 'rm -rf "$frames"' EXIT
cargo v2-showcase --capture "$frames" --frames 540 --overview "$@"
ffmpeg -y -loglevel error -framerate 30 -i "$frames/%05d.png" \
  -vf 'pad=ceil(iw/2)*2:ceil(ih/2)*2' -c:v libx264 -crf 16 -pix_fmt yuv420p \
  -movflags +faststart v2/captures/motion.mp4
echo 'Wrote v2/captures/motion.mp4'
