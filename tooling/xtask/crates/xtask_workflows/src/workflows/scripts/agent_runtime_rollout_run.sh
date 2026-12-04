set -euo pipefail
[[ $ENVIRONMENT =~ ^(dev|prod)$ && $GITHUB_REF == refs/heads/main ]]

fail() {
  echo "::error::$1"
  exit 1
}

bin="$CLI_DIR/teammates_admin"
[[ ${CLI_SHA256:-} =~ ^[0-9a-f]{64}$ ]] || fail "the rollout CLI checksum is missing or invalid"
printf '%s  %s\n' "$CLI_SHA256" "$bin" | sha256sum --check --strict - \
  || fail "the rollout CLI checksum could not be verified"
# Artifact downloads discard executable permissions.
chmod +x "$bin"

[[ $NIX_CACHE_URL =~ ^s3://([a-z0-9.-]+)\?(.*\&)?region=([a-z0-9-]+) ]]
bucket=${BASH_REMATCH[1]}
region=${BASH_REMATCH[3]}
secrets=$(mktemp -d "$RUNNER_TEMP/runtime-update.XXXXXX")
chmod 700 "$secrets"
trap 'rm -rf "$secrets"' EXIT

manifest="$ARTIFACT_DIR/manifest.json"
digest=$(jq -er --arg version "$SOURCE_SHA" \
  'select(.version == $version) | .digest | select(test("^[a-f0-9]{64}$"))' "$manifest")
url=$(AWS_DEFAULT_REGION=$region aws s3 presign --expires-in 7200 \
  "s3://$bucket/agent-runtime-bundles/$SOURCE_SHA/runtime.tar.zst")
echo "::add-mask::$url"
jq -n --arg version "$SOURCE_SHA" --arg digest "$digest" --arg url "$url" \
  '{version:$version,digest:$digest,url:$url}' >"$secrets/request.json"

# The harness records the request and runs it; the CLI holds only the
# environment's teammates operator key (its GitHub environment's secret),
# never database or AWS access.
[[ -n ${TEAMMATES_OPERATOR_KEY:-} ]] \
  || fail "the teammates-$ENVIRONMENT GitHub environment has no TEAMMATES_OPERATOR_KEY secret"

env -u AWS_ACCESS_KEY_ID -u AWS_SECRET_ACCESS_KEY \
  "$bin" runtime update --computer "$COMPUTER" --request "$secrets/request.json" --wait --yes \
  | tee -a "$GITHUB_STEP_SUMMARY"
