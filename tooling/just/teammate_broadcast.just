# Emergency broadcasts to agent teammates, through the harness's internal
# route (`POST /internal/teammate-broadcasts`). For a local stack or dev:
# the defaults reach a local stack's harness with its placeholder internal key
# and sender. Point HARNESS_URL, INTERNAL_API_KEY and BROADCAST_SENDER at
# another environment only with permission; the sender must be in that
# harness's TEAMMATE_BROADCAST_SENDERS. TARGETS is JSON such as
# '{"teams":["<team id>"],"channels":["dev"],"runtimeVersions":["3.1.0"]}';
# '{}' means every teammate.

broadcast_harness := env("HARNESS_URL", "http://localhost:8101")
broadcast_key := env("INTERNAL_API_KEY", "local")
broadcast_sender := env("BROADCAST_SENDER", "macro|local-ops@macro.com")

# Send a notice every matching teammate must read now and act on.
[positional-arguments]
teammate-broadcast-send text targets='{}':
  @just _teammate-broadcast notice "$1" "$2"

# Stop matching teammates: no work, no model calls, no wake, until a resume.
[positional-arguments]
teammate-broadcast-stop text='' targets='{}':
  @just _teammate-broadcast stop "$1" "$2"

# Lift a stop for matching teammates.
[positional-arguments]
teammate-broadcast-resume text='' targets='{}':
  @just _teammate-broadcast resume "$1" "$2"

# A broadcast's matched, delivered and acked counts, and each teammate's receipt.
teammate-broadcast-status id:
  @curl -fsS "{{ broadcast_harness }}/internal/teammate-broadcasts/{{ id }}" \
    -H "x-internal-auth-key: {{ broadcast_key }}" \
    -H "x-internal-macro-user-id: {{ broadcast_sender }}"

[private]
[positional-arguments]
_teammate-broadcast kind text targets:
  #!/usr/bin/env bash
  set -euo pipefail
  body=$(jq -n --arg kind "$1" --arg text "$2" --argjson targets "$3" \
    '{kind: $kind, text: $text, targets: $targets}')
  curl -fsS -X POST "{{ broadcast_harness }}/internal/teammate-broadcasts" \
    -H "x-internal-auth-key: {{ broadcast_key }}" \
    -H "x-internal-macro-user-id: {{ broadcast_sender }}" \
    -H 'content-type: application/json' \
    --data "$body"
