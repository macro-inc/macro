
# Runs after agent_runtime_bundle.sh, which the step embeds first.
# Publish the teammate runtime release named by packages/teammate's version:
# the bundle under agent-runtime-bundles/<sha>/, then the release record
# agent-runtime-bundles/releases/<version>.json. A version is released once,
# from the first commit that published it; a later commit with the same
# version must build the same runtime.

[[ ${GITHUB_REF:-} == refs/heads/main ]] || fail "teammate runtime releases are published only from main, not ${GITHUB_REF:-an unknown ref}"
SOURCE_SHA=$(git rev-parse HEAD)
[[ $SOURCE_SHA == "${GITHUB_SHA:-}" ]] || fail "checked out $SOURCE_SHA, not the workflow's commit ${GITHUB_SHA:-}"

version=$(jq -r .version packages/teammate/package.json)
# SemVer 2.0.0 without build metadata, which would name the same release
# twice.
semver='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$'
[[ $version =~ $semver ]] || fail "packages/teammate/package.json: \"version\" $version is not a SemVer version without build metadata"
major=${BASH_REMATCH[1]}
release_key="$bundles/releases/$version.json"

aws_error() {
  # Keep the full AWS error in the log, including any continuation lines.
  echo "AWS said:"
  cat "$work/aws.err"
}

read_release() {
  tool aws s3api get-object --bucket "$bucket" --key "$release_key" \
    "$work/release.json" >/dev/null 2>"$work/aws.err"
}

# The version is already released. Accept it when it came from this commit
# or holds the same runtime this commit builds; fail when this commit
# changed the runtime without a version bump.
check_released() {
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -e --arg version "$version" --argjson major "$major" '
    .version == $version and .major == $major
    and (.sourceSha | type == "string" and test("^[0-9a-f]{40}$"))
    and (.digest | type == "string" and test("^[0-9a-f]{64}$"))
    and (.muppetApi | type == "number" and . >= 0 and . % 1 == 0)
    and (.packages | type == "object")
    ' "$work/release.json" >/dev/null || fail "$release_key is not a valid release record"
  local released_sha released_digest
  released_sha=$(jq -r .sourceSha "$work/release.json")
  released_digest=$(jq -r .digest "$work/release.json")
  if [[ $released_sha == "$SOURCE_SHA" ]]; then
    echo "Teammate runtime $version is already released from this commit"
    exit 0
  fi
  [[ -n ${digest:-} ]] || build_runtime_bundle
  if [[ $digest == "$released_digest" ]]; then
    echo "Teammate runtime $version is already released from $released_sha with this runtime"
    exit 0
  fi
  # Another zstd can compress the same archive to other bytes: compare the
  # archives themselves.
  tool aws s3api get-object --bucket "$bucket" --key "$bundles/$released_sha/runtime.tar.zst" \
    "$work/released.tar.zst" >/dev/null 2>"$work/aws.err" ||
    { aws_error; fail "reading the runtime released from $released_sha failed"; }
  tool zstd -q -d "$work/released.tar.zst" -o "$work/released.tar"
  if cmp --silent "$work/released.tar" "$work/runtime.tar"; then
    echo "Teammate runtime $version is already released from $released_sha with this runtime"
    exit 0
  fi
  fail "teammate runtime $version is already released from $released_sha, and $SOURCE_SHA builds a different runtime under the same version. Bump \"version\" in packages/teammate/package.json in a new pull request; the PR check \"teammate runtime version\" asks for this when the runtime changes."
}

if read_release; then
  check_released
fi
# S3 can return 403 for a missing key when the key cannot list the bucket.
# The conditional create below resolves that ambiguity.
grep -qE '\((403|404|AccessDenied|NoSuchKey|NotFound)\)' "$work/aws.err" ||
  { aws_error; fail "checking whether teammate runtime $version is released failed"; }

build_runtime_bundle
[[ $(jq -r .teammateVersion "$ARTIFACT_DIR/manifest.json") == "$version" ]] ||
  fail "the built runtime's @macro-inc/teammate is not version $version"
publish_runtime_bundle
# shellcheck disable=SC2016 # the $names are jq's, not the shell's
jq -S --arg version "$version" --argjson major "$major" '{
    version: $version, sourceSha: .version, digest: .digest,
    muppetApi: .muppetApi, major: $major,
    packages: {teammate: .teammateVersion, muppet: .muppetVersion,
      sdk: .sdkVersion, observability: .observabilityVersion}
  }' "$ARTIFACT_DIR/manifest.json" >"$ARTIFACT_DIR/release.json"
if tool aws s3api put-object --bucket "$bucket" --key "$release_key" \
  --if-none-match '*' --body "$ARTIFACT_DIR/release.json" >/dev/null 2>"$work/aws.err"; then
  echo "Released teammate runtime $version from $SOURCE_SHA (SHA-256 $digest)"
  exit 0
fi
grep -q 'PreconditionFailed\|(412)' "$work/aws.err" ||
  { aws_error; fail "publishing $release_key failed"; }
# Another run released this version first: the same rules apply to it.
read_release || { aws_error; fail "$release_key is published but can't be read"; }
check_released
