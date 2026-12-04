# Fail before any side effect unless every input is what a rollout may run
# with. Inputs arrive in the environment (never pasted into this script).
set -euo pipefail

fail() {
  echo "::error::$1"
  exit 1
}

# Prod is gated by the teammates-prod GitHub environment's reviewers and its
# main-only rule; anything else is refused here.
[[ $ENVIRONMENT =~ ^(dev|prod)$ ]] || fail "environment must be dev or prod, not '$ENVIRONMENT'"

# Immutable versions only: a name, a date and a letter. Never a branch,
# 'latest' or 'main'.
[[ "$IMAGE_VERSION" =~ ^[a-z0-9-]+/[0-9]{4}-[0-9]{2}-[0-9]{2}[a-z]$ ]] \
  || fail "image_version '$IMAGE_VERSION' is not like macro-box/2026-11-24a"

# A full commit on main, at or after the agent trace wiring (#12046), so the
# image's agent runtime exports its traces.
TRACE_WIRING=aee4f581307959e81aa25037175675219f3c9ab6
[[ "$SOURCE_SHA" =~ ^[0-9a-f]{40}$ ]] || fail "source_sha must be a full 40-character commit SHA"
# Main's whole history as commits only (no trees or blobs): all the ancestry
# checks below read, and quick. The checkout is a shallow one of a single commit
# (a reused, complete workspace needs no unshallowing).
unshallow=()
[ "$(git rev-parse --is-shallow-repository)" = true ] && unshallow=(--unshallow)
git fetch --quiet --filter=tree:0 "${unshallow[@]}" origin main
git cat-file -e "$SOURCE_SHA^{commit}" 2>/dev/null || fail "source_sha $SOURCE_SHA is not a commit here"
git merge-base --is-ancestor "$SOURCE_SHA" origin/main || fail "source_sha $SOURCE_SHA is not on main"
git merge-base --is-ancestor "$TRACE_WIRING" "$SOURCE_SHA" \
  || fail "source_sha $SOURCE_SHA predates $TRACE_WIRING (agent trace wiring)"

echo "rolling $IMAGE_VERSION (from $SOURCE_SHA) out in $ENVIRONMENT"
