set -uo pipefail
# `pulumi up` of the stacks every service reads from, before any service
# deploys. They hold Doppler projects and certificates every service needs,
# so a plan that would delete or replace anything (a project applied by hand
# from a branch, say) is refused: a person reconciles the code first.
# doppler-projects has one stack, `prod`, for every environment, so the dev
# and prod deploys share it: a run that finds it locked by the other waits
# and tries again.
locked='the stack is currently locked|\[409\] Conflict: Another update is currently in progress'

run() {
  local dir="$1" log="$2"
  shift 2
  (cd "infra/stacks/$dir" && pulumi "$@") >"$log" 2>&1
}

up() {
  local dir="$1" stack="$2" attempt plan log destroyed
  for attempt in 1 2 3 4 5 6 7 8 9 10; do
    plan="$RUNNER_TEMP/plan-$dir-$attempt.json"
    if ! run "$dir" "$plan" preview --json --non-interactive --stack "$stack"; then
      if grep -qE "$locked" "$plan"; then
        echo "::notice::$dir $stack is being updated by another run; waiting (attempt $attempt)"
        sleep 30
        continue
      fi
      cat "$plan"
      return 1
    fi
    destroyed=$(jq -r '.steps[]? | select(.op | test("^(delete|replace|create-replacement|delete-replaced|discard|discard-replaced)$")) | "\(.op) \(.urn)"' "$plan")
    if [[ -n "$destroyed" ]]; then
      while IFS= read -r line; do echo "::error::$dir $stack would $line"; done <<<"$destroyed"
      echo "::error::refusing to apply $dir $stack: reconcile its code with what it manages first"
      return 1
    fi
    log="$RUNNER_TEMP/up-$dir-$attempt.log"
    if run "$dir" "$log" up --yes --non-interactive --stack "$stack"; then
      cat "$log"
      return 0
    fi
    cat "$log"
    if grep -qE "$locked" "$log"; then
      echo "::notice::$dir $stack is being updated by another run; waiting (attempt $attempt)"
      sleep 30
      continue
    fi
    return 1
  done
  echo "::error::$dir $stack stayed locked"
  return 1
}

up doppler-projects macro-inc/prod || exit 1
up internal-pki "macro-inc/$ENVIRONMENT" || exit 1
