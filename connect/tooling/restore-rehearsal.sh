#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 up|check|down" >&2
  exit 2
fi

# Acts on AWS and the prod stack: a person runs it, never automation.
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$repo/infra/stacks/macro-connect"
restore=macro-inc/macro-connect/restore
prod=macro-inc/macro-connect/prod
restore_url=https://connect-restore.dev.macro.com
prod_url=https://connect.macro.com

output() { pulumi stack output "$1" --stack "$restore"; }
fail() { echo "RESTORE FAIL: $1" >&2; exit 1; }

case "$1" in
  up)
    snapshot=$(aws rds describe-db-snapshots \
      --db-instance-identifier macro-connect-prod-db --snapshot-type automated \
      --output json |
      jq -er '[.DBSnapshots[] | select(.Status == "available")] | if length == 0 then error("no available automated snapshot") else max_by(.SnapshotCreateTime) | [.DBSnapshotIdentifier, .SnapshotCreateTime] | @tsv end')
    IFS=$'\t' read -r snapshot_id snapshot_time <<< "$snapshot"
    echo "Restoring snapshot $snapshot_id from $snapshot_time"

    pulumi stack select "$restore" --create
    if pulumi config get restoreKeyFile --stack "$restore" >/dev/null 2>&1; then
      fail 'restore stack already has a customer key; run down first'
    fi
    pulumi config set restoreSnapshot "$snapshot_id" --stack "$restore"
    pulumi stack output imageUri --stack "$prod" |
      pulumi config set restoreImage --stack "$restore"
    # The exported state flows directly to encrypted config; neither secret reaches a log.
    pulumi stack export --show-secrets --stack "$prod" |
      jq -er '[.deployment.resources[] | select(.type == "random:index/randomPassword:RandomPassword" and (.urn | endswith("::macro-connect-prod-db-password"))) | .outputs.result | if type == "object" then (.plaintext | fromjson) else . end][0]' | tr -d '\n' |
      pulumi config set --secret restoreDbPassword --stack "$restore"
    pulumi config get operatorKeyHashes --stack "$prod" |
      pulumi config set --secret operatorKeyHashes --stack "$restore"
    pulumi config get adminTotpSecret --stack "$prod" |
      pulumi config set --secret adminTotpSecret --stack "$restore"

    umask 077
    key_file=$(mktemp "${TMPDIR:-/tmp}/macro-connect-restore-key.XXXXXX")
    printf 'ck_%s_%s\n' "$(cat /proc/sys/kernel/random/uuid)" \
      "$(head -c 32 /dev/urandom | base64 | tr '+/' '-_' | tr -d '=\n')" > "$key_file"
    pulumi config set restoreKeyFile "$key_file" --stack "$restore"
    jq -Rsc '[{name: "restore-rehearsal", key: rtrimstr("\n"), origins: ["http://localhost:3000"]}]' "$key_file" |
      pulumi config set --secret customers --stack "$restore"
    echo "Integration customer key file: $key_file"

    pulumi preview --diff --stack "$restore"
    pulumi up --yes --stack "$restore"
    cluster=$(output clusterArn)
    service=$(output serviceArn)
    want=$(output taskDefinitionArn)
    aws ecs wait services-stable --cluster "$cluster" --services "$service"
    serving=$(aws ecs describe-services --cluster "$cluster" --services "$service" \
      --query 'services[0].deployments[?status==`PRIMARY`].taskDefinition | [0]' --output text)
    [[ $serving == "$want" ]] || fail 'ECS is serving a different task definition'
    curl --fail --silent --show-error --output /dev/null "$restore_url/health"
    ;;
  check)
    key_file=$(pulumi config get restoreKeyFile --stack "$restore") || fail 'customer key file config'
    [[ -f $key_file ]] || fail 'customer key file is missing'
    [[ -n ${CONNECT_OPERATOR_KEY:-} ]] || fail 'CONNECT_OPERATOR_KEY is required'
    [[ -n ${CONNECT_ADMIN_TOTP_SECRET:-} ]] || fail 'CONNECT_ADMIN_TOTP_SECRET is required'
    CONNECT_IT_CUSTOMER_KEY=$(cat "$key_file") SQLX_OFFLINE=true cargo run --quiet -p connect_integration -- \
      --base-url "$restore_url" --redirect-origin http://localhost:3000 \
      --acceptance --dcr-only || fail 'integration suite'

    # Both factors: the key, and the current TOTP code (prod and the restored
    # copy share the secret), neither in an argument.
    list_customers() {
      local otp
      otp=$(printf '%s\n' "$CONNECT_ADMIN_TOTP_SECRET" | SQLX_OFFLINE=true cargo run --quiet -p connect_service --bin connect_api -- totp-code) || return 1
      printf 'Authorization: Bearer %s\nx-connect-operator-otp: %s\n' "$CONNECT_OPERATOR_KEY" "$otp" |
        curl --fail --silent --show-error -H @- "$1/v1/operator/customers"
    }
    prod_customers=$(list_customers "$prod_url") || fail 'prod customer query'
    restore_customers=$(list_customers "$restore_url") || fail 'restore customer query'
    prod_ids=$(jq -cer '[(if type == "array" then . else (.customers // []) end)[] | (.id // .account.id) | select(. != null)] | unique | sort' <<< "$prod_customers") || fail 'prod customer data'
    restore_ids=$(jq -cer '[(if type == "array" then . else (.customers // []) end)[] | (.id // .account.id) | select(. != null)] | unique | sort' <<< "$restore_customers") || fail 'restore customer data'
    prod_count=$(jq 'length' <<< "$prod_ids")
    restore_count=$(jq 'length' <<< "$restore_ids")
    [[ $prod_count -gt 0 ]] || fail 'prod customer list has no ids'
    [[ $restore_count -gt 0 ]] || fail 'restored copy has no customers'
    jq -en --argjson prod "$prod_ids" --argjson restore "$restore_ids" \
      'all($prod[]; . as $id | $restore | index($id) != null)' \
      >/dev/null || fail 'prod customer ids are missing from restored copy'
    echo "Customer counts: prod=$prod_count restore=$restore_count"
    echo 'RESTORE PASS'
    ;;
  down)
    key_file=$(pulumi config get restoreKeyFile --stack "$restore")
    pulumi destroy --yes --stack "$restore"
    # Keep the tracked config file, then drop the secrets `up` wrote into it.
    pulumi stack rm --yes --preserve-config "$restore"
    git -C "$repo" checkout -- infra/stacks/macro-connect/Pulumi.restore.yaml
    rm -f -- "$key_file"
    ;;
  *)
    echo "usage: $0 up|check|down" >&2
    exit 2
    ;;
esac
