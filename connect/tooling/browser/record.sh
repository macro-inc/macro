#!/usr/bin/env bash
# Record the Connect browser's whole desktop, address bar included, for vendor
# demo videos: connect/tooling/browser/record.sh <out.mp4> <seconds>. Open a new window
# first so other tabs stay out of the shot. Reads x11vnc on loopback; the browser
# container's X socket isn't reachable from the host.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
unset LD_LIBRARY_PATH
ffmpeg="$(nix build --no-link --print-out-paths nixpkgs#ffmpeg.bin)/bin/ffmpeg"
timeout "$2" python3 -I "$here/record_frames.py" 5 |
  "$ffmpeg" -hide_banner -loglevel error -y -f rawvideo -pixel_format bgr0 \
    -video_size 1600x1000 -framerate 5 -i - -c:v libx264 -preset veryfast \
    -crf 26 -pix_fmt yuv420p -movflags +faststart "$1"
