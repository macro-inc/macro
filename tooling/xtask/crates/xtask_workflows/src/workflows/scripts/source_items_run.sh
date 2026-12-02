# On the in-VPC migrator runner: verify the CLI the build job made, read the
# environment's database URL with the runner's own credentials, check it names
# that environment's instance, point it at the read replica when asked, and run
# the command. docs/runbooks/source-items.md says what each command prints.
set -euo pipefail

fail() {
  echo "::error::$1"
  exit 1
}

# Workflow commands decode %25, %0D and %0A in their value; escape them so the
# mask registers the string the log would show.
mask() {
  local value=$1
  value=${value//'%'/'%25'}
  value=${value//$'\r'/'%0D'}
  value=${value//$'\n'/'%0A'}
  echo "::add-mask::$value"
}

bin="$CLI_DIR/source_items"
[[ ${CLI_SHA256:-} =~ ^[0-9a-f]{64}$ ]] || fail "the CLI checksum is missing or invalid"
printf '%s  %s\n' "$CLI_SHA256" "$bin" | sha256sum --check --strict - \
  || fail "the CLI checksum could not be verified"
# Artifact downloads discard executable permissions.
chmod +x "$bin"

case "$ENVIRONMENT" in
  dev | prod) ;;
  *) fail "environment must be dev or prod, not '$ENVIRONMENT'" ;;
esac
primary="macro-db-$ENVIRONMENT"
secret=$primary
secret_url=$(aws secretsmanager get-secret-value --secret-id "$secret" --query SecretString --output text)
mask "$secret_url"

# postgres://user:password@host[:port]/database[?params]. Nothing from the URL
# goes into an error message.
[[ $secret_url =~ ^(postgres(ql)?://)([^@/?#]+)@([^:/?#]+)(:[0-9]+)?/([^/?#]+)(\?([^#]*))?$ ]] \
  || fail "the $secret URL is not postgres://user:password@host[:port]/database[?params]"
scheme=${BASH_REMATCH[1]}
userinfo=${BASH_REMATCH[3]}
host=${BASH_REMATCH[4]}
port=${BASH_REMATCH[5]}
database=${BASH_REMATCH[6]}
query=${BASH_REMATCH[8]}
mask "$userinfo"
[[ $userinfo == *:* ]] && mask "${userinfo#*:}"

# The environment's own instance (infra/stacks/macrodb), never another
# environment's, a proxy or an alias.
[[ $host =~ ^$primary(\.[a-z0-9]+\.[a-z0-9-]+\.rds\.amazonaws\.com)$ ]] \
  || fail "the $secret URL's host is not $primary.<id>.<region>.rds.amazonaws.com"
domain=${BASH_REMATCH[1]}
[[ $database == macrodb ]] || fail "the $secret URL's database is not macrodb"

# Only parameters that neither redirect the connection (host, hostaddr, port,
# dbname) nor reach SQLx's log of parameters it does not know. TLS is required
# at least; a secret's verify-ca or verify-full stays.
sslmode=require
params=()
if [[ -n $query ]]; then
  IFS='&' read -r -a pairs <<<"$query"
  for pair in "${pairs[@]}"; do
    key=${pair%%=*}
    value=${pair#*=}
    case "$key" in
      sslmode)
        case "$value" in
          disable | allow | prefer | require) ;;
          verify-ca | verify-full) sslmode=$value ;;
          *) fail "the $secret URL's sslmode is not one this run knows" ;;
        esac
        ;;
      sslrootcert | application_name) params+=("$pair") ;;
      # Not even the key: it comes from the secret.
      *) fail "the $secret URL has a parameter this run does not accept" ;;
    esac
  done
fi
params+=("sslmode=$sslmode")

case "$DATABASE" in
  primary) ;;
  # The replica is a physical copy of the primary, so the same credentials
  # work; only the instance endpoint differs. The CLI then checks on every
  # connection that the server is a standby.
  replica) host="$primary-read-replica$domain" ;;
  *) fail "database must be primary or replica, not '$DATABASE'" ;;
esac
database_url="$scheme$userinfo@$host$port/$database?$(IFS='&'; echo "${params[*]}")"
mask "$database_url"

echo "running $COMMAND on $host ($ENVIRONMENT $DATABASE)"
# exec: a cancelled job signals the CLI itself, which drops its connection; the
# server then rolls back the open batch.
DATABASE_URL=$database_url exec "$bin" --on "$DATABASE" "$COMMAND"
