# In the teammates-<env> GitHub environment: publish the image through the
# environment's teammates control plane, wait until every admitting host has
# staged it, then make it the desired image of both families. The harness
# converges every computer onto it. The only credential is the environment's
# TEAMMATES_OPERATOR_KEY; teammates_admin sends GITHUB_RUN_ID as the actor.
set -euo pipefail

fail() {
  echo "::error::$1"
  exit 1
}

[[ $ENVIRONMENT =~ ^(dev|prod)$ ]] || fail "environment must be dev or prod, not '$ENVIRONMENT'"
[[ -n ${TEAMMATES_OPERATOR_KEY:-} ]] \
  || fail "the teammates-$ENVIRONMENT GitHub environment has no TEAMMATES_OPERATOR_KEY secret"

bin="$CLI_DIR/teammates_admin"
[[ ${CLI_SHA256:-} =~ ^[0-9a-f]{64}$ ]] || fail "the rollout CLI checksum is missing or invalid"
printf '%s  %s\n' "$CLI_SHA256" "$bin" | sha256sum --check --strict - \
  || fail "the rollout CLI checksum could not be verified"
# Artifact downloads discard executable permissions.
chmod +x "$bin"

files="$FILES_DIR/files.json"
[ -s "$files" ] || fail "the build job's digests are missing"

"$bin" images publish --version "$IMAGE_VERSION" --manifest "$files" --by "$RUN_URL" \
  | tee -a "$GITHUB_STEP_SUMMARY"
# Staging downloads the files on every host and builds the goldens; under the
# job's timeout, so a failed wait still reports.
"$bin" images wait-staged "$IMAGE_VERSION" --timeout-minutes "$STAGE_TIMEOUT_MINUTES"
for family in agent regular; do
  "$bin" images set-desired "$family" "$IMAGE_VERSION" --by "$RUN_URL" --yes \
    | tee -a "$GITHUB_STEP_SUMMARY"
done
