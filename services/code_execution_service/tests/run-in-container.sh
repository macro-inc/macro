#!/usr/bin/env bash
# Build and run code_execution_service's sandbox tests (tests/sandbox.rs,
# tests/outbound_suite.rs, tests/audit_probes.rs, tests/escalation.rs and
# tests/latency.rs) in a privileged container with a private cgroup
# namespace and a read-only root, under the service's own entrypoint, as
# production runs them.
# Extra arguments go to each test binary (a filter, --nocapture). Needs
# Docker; `just code-sandbox-test`.
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
cd "$root"
image=code-execution-sandbox-test:local
docker build -q -t "$image" -f docker/code_execution_service/test.Dockerfile docker/code_execution_service >/dev/null
cargo build -p code_execution_service --bin code_sandbox_init --bin code_sandbox_spawner
for target in sandbox outbound_suite audit_probes escalation latency; do
  tests="$(cargo test -p code_execution_service --test "$target" --no-run --message-format=json \
    | jq -r --arg target "$target" 'select(.reason == "compiler-artifact" and .target.name == $target and .executable != null) | .executable' \
    | tail -n1)"
  init="$(dirname "$(dirname "$tests")")/code_sandbox_init"
  spawner="$(dirname "$(dirname "$tests")")/code_sandbox_spawner"
  mounts=(
    -v "$init:$init:ro"
    -v "$tests:/app/sandbox-tests:ro"
    -v "$spawner:/app/code_sandbox_spawner:ro"
    -v "$root/docker/code_execution_service/entrypoint.sh:/app/code-execution-entrypoint.sh:ro"
  )
  # Binaries built by Nix load their libraries from the store.
  if [ -d /nix/store ]; then mounts+=(-v /nix/store:/nix/store:ro); fi
  echo "== $target"
  docker run --rm --privileged --cgroupns=private --memory 6g -e NO_COLOR=1 \
    --read-only --tmpfs /run:rw,nosuid,nodev,noexec,mode=0755,size=128m \
    --tmpfs /tmp:rw,nosuid,nodev,noexec,size=64m \
    "${mounts[@]}" --entrypoint /app/code-execution-entrypoint.sh "$image" \
    /app/sandbox-tests --include-ignored --test-threads=1 "$@"
done
