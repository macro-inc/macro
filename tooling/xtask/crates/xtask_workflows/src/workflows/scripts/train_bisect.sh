#!/usr/bin/env bash
# Warm-cache first-parent binary search for the post-merge CI train.
#
# Runs in-place inside a warm Namespace runner workspace (reusing mounted
# `target/`, `node_modules`, Nix store, and remote `sccache`) across every
# bisect step, confirms the transition boundary twice to reject flaky tests,
# and writes `culprit_sha` + `parent_sha` to `$GITHUB_OUTPUT`.
set -euo pipefail

: "${LANE:?LANE must be set (static|web|rust|e2e)}"
: "${GOOD_SHA:?GOOD_SHA must be set}"
: "${BAD_SHA:?BAD_SHA must be set}"
: "${TEST_FILTER:?TEST_FILTER must be set}"

for sha_name in GOOD_SHA BAD_SHA; do
  val="${!sha_name}"
  if [[ ! "$val" =~ ^[0-9a-f]{40}$ ]]; then
    echo "::error::$sha_name must be a full 40-char commit SHA (got: $val)"
    exit 1
  fi
done

if ! git merge-base --is-ancestor "$GOOD_SHA" "$BAD_SHA"; then
  echo "::error::$GOOD_SHA is not an ancestor of $BAD_SHA"
  exit 1
fi

case "$LANE" in
  web|e2e)
    LANE_PATHSPECS=(apps/web packages package.json bun.lock Cargo.toml Cargo.lock crates/engines crates/local_cache crates/ai/agent_fold crates/platform/natural_time)
    ;;
  rust)
    LANE_PATHSPECS=(crates services vendor tooling/xtask Cargo.toml Cargo.lock .sqlx .cargo .config static_assets)
    ;;
  static)
    LANE_PATHSPECS=(apps packages crates services tooling infra checks rules Cargo.toml Cargo.lock package.json bun.lock)
    ;;
  *)
    echo "::error::Unknown lane: $LANE"
    exit 1
    ;;
esac

# Build oldest-first first-parent candidate list, narrowed to commits touching
# the lane's files (falling back to all first-parent commits if empty).
mapfile -t CANDIDATES < <(git rev-list --first-parent --reverse "$GOOD_SHA..$BAD_SHA" -- "${LANE_PATHSPECS[@]}")
if [ "${#CANDIDATES[@]}" -eq 0 ]; then
  mapfile -t CANDIDATES < <(git rev-list --first-parent --reverse "$GOOD_SHA..$BAD_SHA")
fi
if [ "${#CANDIDATES[@]}" -eq 0 ]; then
  echo "::error::No commits found between $GOOD_SHA and $BAD_SHA"
  exit 1
fi

echo "Bisecting ${#CANDIDATES[@]} candidate commit(s) on lane=$LANE filter=$TEST_FILTER"

PREV_LOCK_HASH=""

sync_workspace_for_commit() {
  local sha="$1"
  git checkout --detach --force "$sha" >/dev/null 2>&1
  if [ "$LANE" = "web" ] || [ "$LANE" = "e2e" ] || [ "$LANE" = "static" ]; then
    local lock_hash=""
    if [ -f bun.lock ]; then
      lock_hash=$(sha256sum bun.lock package.json 2>/dev/null | sha256sum | awk '{print $1}')
    fi
    if [ -n "$lock_hash" ] && [ "$lock_hash" != "$PREV_LOCK_HASH" ]; then
      if [ -n "$PREV_LOCK_HASH" ]; then
        echo "  bun.lock/package.json changed; syncing workspace packages..."
        bun install --frozen-lockfile >/dev/null 2>&1 || return 125
      fi
      PREV_LOCK_HASH="$lock_hash"
    fi
  fi
  return 0
}

run_predicate() {
  local sha="$1"
  sync_workspace_for_commit "$sha" || return 125

  case "$LANE" in
    web)
      (cd apps/web && bun run test -- --run "$TEST_FILTER")
      ;;
    e2e)
      if [[ "$TEST_FILTER" == *pptx* ]]; then
        (cd apps/web && npx playwright test --config=tests/engines/pptx/playwright.config.ts "$TEST_FILTER")
      elif [[ "$TEST_FILTER" == *tests/functional/* || "$TEST_FILTER" == functional:* ]]; then
        local spec="${TEST_FILTER#functional:}"
        (cd apps/web && npx playwright test --config=tests/functional/playwright.config.ts "$spec")
      elif [[ "$TEST_FILTER" =~ tests/ui/([^/]+)/ ]]; then
        local suite="${BASH_REMATCH[1]}"
        (cd apps/web && npx playwright test --config="tests/ui/${suite}/playwright.config.ts" "$TEST_FILTER")
      else
        (cd apps/web && npx playwright test "$TEST_FILTER")
      fi
      ;;
    rust)
      if [[ "$TEST_FILTER" == *"("* ]]; then
        cargo nextest run --workspace --no-fail-fast -E "$TEST_FILTER"
      else
        cargo nextest run --workspace --no-fail-fast "$TEST_FILTER"
      fi
      ;;
    static)
      case "$TEST_FILTER" in
        fmt)
          cargo fmt --all -- --check
          ;;
        clippy)
          cargo clippy --workspace --all-targets -- -D warnings
          ;;
        typecheck)
          (cd apps/web && bun run type-check)
          ;;
        biome)
          (cd apps/web && biome ci --no-errors-on-unmatched --error-on-warnings)
          ;;
        checks)
          python3 checks/run.py
          ;;
        *)
          if [[ "$TEST_FILTER" == apps/web* || "$TEST_FILTER" == packages/* ]]; then
            (cd apps/web && bun run type-check)
          else
            cargo check -p "$TEST_FILTER" --all-targets
          fi
          ;;
      esac
      ;;
  esac
}

echo "::group::Confirm BAD_SHA ($BAD_SHA) reproduces failure"
set +e
run_predicate "$BAD_SHA"
bad_rc=$?
set -e
echo "::endgroup::"
if [ "$bad_rc" -eq 0 ]; then
  echo "BAD_SHA ($BAD_SHA) passed on reproduction; failing test appears flaky or already fixed."
  echo "status=not-reproducible" >> "$GITHUB_OUTPUT"
  exit 0
fi

# Binary search for the earliest candidate commit where the predicate fails.
low=0
high=$(( ${#CANDIDATES[@]} - 1 ))
step=0

while [ "$low" -lt "$high" ]; do
  mid=$(( (low + high) / 2 ))
  sha="${CANDIDATES[$mid]}"
  step=$((step + 1))
  echo "::group::Bisect step $step: testing [${mid}/${#CANDIDATES[@]}] ${sha:0:12}"
  set +e
  run_predicate "$sha"
  rc=$?
  set -e
  echo "::endgroup::"

  if [ "$rc" -eq 125 ]; then
    echo "Commit ${sha:0:12} unbuildable (exit 125); stepping right."
    low=$((mid + 1))
  elif [ "$rc" -eq 0 ]; then
    echo "PASS at ${sha:0:12}"
    low=$((mid + 1))
  else
    echo "FAIL at ${sha:0:12} (exit $rc)"
    high="$mid"
  fi
done

CULPRIT_SHA="${CANDIDATES[$low]}"
PARENT_SHA=$(git rev-parse "${CULPRIT_SHA}^1")

# Flake immunity: verify culprit fails a second time AND its first parent passes.
echo "::group::Confirm culprit ${CULPRIT_SHA:0:12} fails a second time"
set +e
run_predicate "$CULPRIT_SHA"
culprit_rc=$?
set -e
echo "::endgroup::"

echo "::group::Confirm parent ${PARENT_SHA:0:12} passes"
set +e
run_predicate "$PARENT_SHA"
parent_rc=$?
set -e
echo "::endgroup::"

if [ "$culprit_rc" -eq 0 ] || [ "$parent_rc" -ne 0 ]; then
  echo "::warning::Transition ${PARENT_SHA:0:12} -> ${CULPRIT_SHA:0:12} did not confirm cleanly (parent=$parent_rc, culprit=$culprit_rc); likely flaky test."
  echo "status=flaky" >> "$GITHUB_OUTPUT"
  exit 0
fi

echo "Confirmed culprit: $CULPRIT_SHA (parent $PARENT_SHA)"
{
  echo "status=confirmed"
  echo "culprit_sha=$CULPRIT_SHA"
  echo "parent_sha=$PARENT_SHA"
} >> "$GITHUB_OUTPUT"
