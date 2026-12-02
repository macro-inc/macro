# On the in-VPC migrator runner: verify the CLI the build job made, read the
# environment's database URL with the runner's own credentials, point it at the
# read replica when asked, and run the command. docs/runbooks/source-items.md
# says what each command does and prints.
set -euo pipefail

fail() {
  echo "::error::$1"
  exit 1
}

bin="$CLI_DIR/source_items"
[[ ${CLI_SHA256:-} =~ ^[0-9a-f]{64}$ ]] || fail "the CLI checksum is missing or invalid"
printf '%s  %s\n' "$CLI_SHA256" "$bin" | sha256sum --check --strict - \
  || fail "the CLI checksum could not be verified"
# Artifact downloads discard executable permissions.
chmod +x "$bin"

case "$ENVIRONMENT" in
  dev) secret=macro-db-dev ;;
  prod) secret=macro-db-prod ;;
  *) fail "environment must be dev or prod, not '$ENVIRONMENT'" ;;
esac
database_url=$(aws secretsmanager get-secret-value --secret-id "$secret" --query SecretString --output text)
echo "::add-mask::$database_url"
if [[ $database_url != *sslmode=* ]]; then
  if [[ $database_url == *"?"* ]]; then database_url="$database_url&sslmode=require"; else database_url="$database_url?sslmode=require"; fi
fi

case "$DATABASE" in
  primary) ;;
  replica)
    # The replica is a physical copy of the primary, so the same credentials
    # work; only the instance endpoint differs: macro-db-<env>-read-replica
    # beside macro-db-<env> (infra/stacks/macrodb). The CLI then checks that
    # the server it reached is a standby.
    primary="macro-db-$ENVIRONMENT"
    pattern="^([a-z]+://[^@/]+@)$primary(\.[a-z0-9]+\.[a-z0-9-]+\.rds\.amazonaws\.com)([:/?].*)$"
    [[ $database_url =~ $pattern ]] \
      || fail "the $secret URL's host is not $primary.<id>.<region>.rds.amazonaws.com, so the replica's can't be derived from it"
    database_url="${BASH_REMATCH[1]}$primary-read-replica${BASH_REMATCH[2]}${BASH_REMATCH[3]}"
    echo "::add-mask::$database_url"
    ;;
  *) fail "database must be primary or replica, not '$DATABASE'" ;;
esac

echo "running $COMMAND on the $ENVIRONMENT $DATABASE"
# exec: a cancelled job signals the CLI itself, which drops its connection; the
# server then rolls back the open batch.
DATABASE_URL=$database_url exec "$bin" --on "$DATABASE" "$COMMAND"
