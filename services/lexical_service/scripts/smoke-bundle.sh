#!/usr/bin/env bash
# Builds the server bundle the way docker/lexical-service.Dockerfile does and
# boots it until /health answers. Unit tests import the TypeScript sources, so
# only this catches a bundle that dies at startup, e.g. a dependency that reads
# files relative to its own path once it is bundled.
set -euo pipefail

cd "$(dirname "$0")/.."
# The bundle sits two levels below the repository root, like /app/server.bundle.js
# in the image, so its external imports resolve against the root node_modules.
out_dir="$(cd ../.. && pwd)/.lexical-bundle-smoke"
rm -rf "$out_dir"
mkdir -p "$out_dir"
trap 'kill "${pid:-}" 2>/dev/null || true; rm -rf "$out_dir"' EXIT

bun run bundle --outfile="$out_dir/server.bundle.js"

port="${SMOKE_PORT:-18096}"
PORT="$port" \
  INTERNAL_AUTH_KEY=smoke \
  SYNC_SERVICE_AUTH_KEY=smoke \
  SYNC_SERVICE_URL=http://127.0.0.1:9 \
  bun "$out_dir/server.bundle.js" &
pid=$!

for _ in $(seq 1 60); do
  if ! kill -0 "$pid" 2>/dev/null; then
    wait "$pid" || true
    echo "lexical-service bundle exited during startup" >&2
    exit 1
  fi
  if curl -fsS "http://127.0.0.1:$port/health" >/dev/null 2>&1; then
    echo "lexical-service bundle is healthy"
    exit 0
  fi
  sleep 0.5
done
echo "lexical-service bundle did not answer /health within 30s" >&2
exit 1
