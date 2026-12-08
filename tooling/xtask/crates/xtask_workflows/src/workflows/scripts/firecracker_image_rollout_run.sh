# Publish the image through the environment's teammates control plane, wait
# until every admitting host has staged it, then make it the desired image of
# both families. The harness converges every computer onto it. The CLI's only
# credential is the environment's TEAMMATES_OPERATOR_KEY, read from
# agent-harness-service's Doppler config; it sends GITHUB_RUN_ID as the actor.
set -euo pipefail

fail() {
  echo "::error::$1"
  exit 1
}

[[ $ENVIRONMENT =~ ^(dev|prod)$ ]] || fail "environment must be dev or prod, not '$ENVIRONMENT'"

bin="$CLI_DIR/teammates_admin"
[[ ${CLI_SHA256:-} =~ ^[0-9a-f]{64}$ ]] || fail "the rollout CLI checksum is missing or invalid"
printf '%s  %s\n' "$CLI_SHA256" "$bin" | sha256sum --check --strict - \
  || fail "the rollout CLI checksum could not be verified"
# Artifact downloads discard executable permissions.
chmod +x "$bin"

files="$FILES_DIR/files.json"
[ -s "$files" ] || fail "the build job's digests are missing"

case $ENVIRONMENT in
  dev) config=dev ;;
  prod) config=prd ;;
esac
secrets=$(mktemp -d "$RUNNER_TEMP/image-rollout.XXXXXX")
chmod 700 "$secrets"
trap 'rm -rf "$secrets"' EXIT
curl --fail --silent --show-error --retry 3 \
  --header "Authorization: Bearer $DOPPLER_TOKEN" \
  "https://api.doppler.com/v3/configs/config/secrets/download?project=agent-harness-service&config=$config&format=json&secrets=TEAMMATES_OPERATOR_KEY" \
  >"$secrets/harness.json" || fail "agent-harness-service/$config's operator key could not be read from Doppler"
operator_key=$(jq -er '.TEAMMATES_OPERATOR_KEY | strings | select(length > 0)' "$secrets/harness.json") \
  || fail "agent-harness-service/$config has no TEAMMATES_OPERATOR_KEY in Doppler"
echo "::add-mask::$operator_key"
unset DOPPLER_TOKEN
export TEAMMATES_OPERATOR_KEY=$operator_key

"$bin" --env "$ENVIRONMENT" images publish --version "$IMAGE_VERSION" --manifest "$files" --by "$RUN_URL" --yes \
  | tee -a "$GITHUB_STEP_SUMMARY"
# Staging downloads the files on every host and builds the goldens; under the
# job's timeout, so a failed wait still reports.
"$bin" --env "$ENVIRONMENT" images wait-staged "$IMAGE_VERSION" --timeout-minutes "$STAGE_TIMEOUT_MINUTES"
for family in agent regular; do
  "$bin" --env "$ENVIRONMENT" images set-desired "$family" "$IMAGE_VERSION" --by "$RUN_URL" --yes \
    | tee -a "$GITHUB_STEP_SUMMARY"
done
