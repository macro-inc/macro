#!/usr/bin/env bash
# Checks connect/tooling/local.sh starts Connect on another port when the one it picked
# is taken before Connect binds it. Main CI run 43528267552 failed that way:
# AddrInUse right after migrations, the picked port lost to a mock vendor's
# ephemeral port. Needs what local.sh needs (Macro's nix develop and docker, or
# CONNECT_DATABASE_URL).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
holder=
trap 'if [[ -n "$holder" ]]; then kill "$holder" 2>/dev/null || true; fi; rm -rf "$dir"' EXIT

# Hold a port the way a mock vendor would: bound and listening on 127.0.0.1.
python3 -c '
import socket, sys, time
s = socket.socket(); s.bind(("127.0.0.1", 0)); s.listen()
print(s.getsockname()[1], flush=True)
time.sleep(600)' >"$dir/port" &
holder=$!
for ((i = 0; i < 50; i++)); do [[ -s "$dir/port" ]] && break; sleep 0.1; done
port=$(<"$dir/port")
[[ -n "$port" ]] || { echo "FAIL could not hold a port" >&2; exit 1; }

code=0
(unset CONNECT_PORT; CONNECT_LOCAL_TRY_PORT=$port "$here/local.sh" check todoist) >"$dir/out" 2>&1 || code=$?
if [[ $code -ne 0 ]] || ! grep -q "port $port was taken before Connect bound it; trying another" "$dir/out"; then
  echo "FAIL a taken port: exit $code" >&2
  tail -n 40 "$dir/out" >&2
  exit 1
fi
echo "ok a taken port is retried on another"
