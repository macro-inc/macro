# Post-merge CI train inspection, triage, bisection, and direct landing.

# Show ASCII train-track diagram of main, train/checkpoint, last-green, and all 4 lanes (--json | --watch).
train-status *ARGS:
  node --disable-warning=ExperimentalWarning --disable-warning=MODULE_TYPELESS_PACKAGE_JSON tooling/xtask/crates/xtask_workflows/src/workflows/scripts/post_merge_cli.ts status "$@"

# Inspect failing train lanes, failed jobs/steps, and suspect commits (optionally pass static|web|rust|e2e).
train-triage LANE="":
  node --disable-warning=ExperimentalWarning --disable-warning=MODULE_TYPELESS_PACKAGE_JSON tooling/xtask/crates/xtask_workflows/src/workflows/scripts/post_merge_cli.ts triage "$1"

# Trigger the warm-cache cloud bisector on main for a failing test or static check.
train-bisect LANE GOOD BAD FILTER:
  node --disable-warning=ExperimentalWarning --disable-warning=MODULE_TYPELESS_PACKAGE_JSON tooling/xtask/crates/xtask_workflows/src/workflows/scripts/post_merge_cli.ts bisect "$1" "$2" "$3" "$4"

# Rebase the current clean commit(s) onto origin/main and fast-forward push directly to main.
# Pass --no-check only if you already ran `just check` on this exact tree.
land *ARGS:
  #!/usr/bin/env bash
  set -euo pipefail
  run_checks=true
  for arg in "$@"; do
    case "$arg" in
      --no-check) run_checks=false ;;
      *) echo "Usage: just land [--no-check]" >&2; exit 2 ;;
    esac
  done
  if [ -n "$(git status --porcelain)" ]; then
    echo "Working tree has uncommitted changes; commit them before landing." >&2
    exit 1
  fi
  if [ "$run_checks" = true ]; then
    just check
  fi
  for attempt in 1 2 3; do
    git fetch origin main --quiet
    git rebase origin/main
    if git push origin HEAD:refs/heads/main; then
      sha=$(git rev-parse --short HEAD)
      echo "Landed $sha on main. Check status with: just train-status"
      exit 0
    fi
    if [ "$attempt" -lt 3 ]; then
      echo "main moved during push (attempt $attempt/3); rebasing and retrying..."
    fi
  done
  echo "Failed to fast-forward push to main after 3 attempts." >&2
  exit 1
