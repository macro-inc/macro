# Fail before the build unless the inputs name a run the runbook allows.
# Inputs arrive in the environment (never pasted into this script).
set -euo pipefail

fail() {
  echo "::error::$1"
  exit 1
}

[[ $ENVIRONMENT == dev || $ENVIRONMENT == prod ]] || fail "environment must be dev or prod, not '$ENVIRONMENT'"
[[ $COMMAND == status || $COMMAND == backfill || $COMMAND == audit ]] \
  || fail "command must be status, backfill or audit, not '$COMMAND'"
[[ $DATABASE == primary || $DATABASE == replica ]] || fail "database must be primary or replica, not '$DATABASE'"
[[ $COMMAND != backfill || $DATABASE == primary ]] || fail "the backfill writes, so it runs only on the primary"
# The runner can read every environment's database URL, so whatever it runs is
# reviewed code: dev too.
[[ $GITHUB_REF == refs/heads/main ]] || fail "runs only from main, not $GITHUB_REF"

echo "$COMMAND on the $ENVIRONMENT $DATABASE"
