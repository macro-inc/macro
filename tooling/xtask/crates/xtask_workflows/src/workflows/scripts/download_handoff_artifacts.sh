set -euo pipefail

: "${RUN_ID:?RUN_ID is required}"
: "${RUN_ATTEMPT:?RUN_ATTEMPT is required}"
: "${SERVICE:?SERVICE is required}"

if ! command -v nsc >/dev/null 2>&1; then
  echo "::error::nsc CLI not found — this job expects a Namespace runner (or add namespacelabs/nscloud-setup)"
  exit 1
fi
mkdir -p "$RUNNER_TEMP/handoff"

# Each build uploads under the attempt that ran it. "Re-run failed jobs" keeps
# the builds that passed on an earlier attempt, so look from this attempt back
# to the first and take the newest upload. Only "not found" moves on to an
# older attempt; any other failure stops here.
download() {
  local file=$1 attempt key log
  log=$(mktemp)
  for ((attempt = RUN_ATTEMPT; attempt >= 1; attempt--)); do
    key="handoff/$RUN_ID-$attempt/$SERVICE/$file"
    if nsc artifact download "$key" "$RUNNER_TEMP/handoff/$file" >"$log" 2>&1; then
      cat "$log"
      echo "Using $key"
      return 0
    fi
    # The CLI answers a missing key with exactly this line (plus a banner).
    if ! grep -qxE "Failed: ${key//./\\.} not found in namespace \"[^\"]*\"" "$log"; then
      cat "$log" >&2
      echo "::error::Could not download $key"
      return 1
    fi
    echo "Attempt $attempt uploaded no $SERVICE/$file"
  done
  echo "::error::No attempt of run $RUN_ID has $SERVICE/$file. Handoffs expire 24 hours after upload: re-run all jobs to rebuild it."
  return 1
}

if [[ "${HAS_BINARIES:-}" == "true" ]]; then
  download prebuilt-binaries.tar.gz
fi
if [[ "${HAS_LAMBDAS:-}" == "true" ]]; then
  download lambda-artifacts.tar.gz
fi
