
# Runs after agent_runtime_bundle.sh, which the step embeds first.
# Release the runtime this commit builds, unless the catalog has it.
# packages/teammate's `version` owns major.minor; the release takes the next
# free patch in it (the version as written for the first release of a
# major.minor). Every object is created once and never overwritten:
#   agent-runtime-bundles/<sha>/{runtime.tar.zst,manifest.json}  the bundle
#   agent-runtime-bundles/releases/<version>.json                its release
#   agent-runtime-bundles/derivations/<drv>.json                 drvPath → version
# The derivation index answers "is this runtime released?" without a build
# or a bucket listing, which the deploy key can't do.

[[ ${GITHUB_REF:-} == refs/heads/main ]] || fail "teammate runtime releases are published only from main, not ${GITHUB_REF:-an unknown ref}"
SOURCE_SHA=$(git rev-parse HEAD)
[[ $SOURCE_SHA == "${GITHUB_SHA:-}" ]] || fail "checked out $SOURCE_SHA, not the workflow's commit ${GITHUB_SHA:-}"

package_version=$(jq -r .version packages/teammate/package.json)
[[ $package_version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
  fail "packages/teammate/package.json: \"version\" $package_version must be major.minor.patch; releases publish no prereleases or build metadata"
major=${BASH_REMATCH[1]}
minor=${BASH_REMATCH[2]}
first_patch=${BASH_REMATCH[3]}
# The most patches one run looks through, and the most it tries to claim.
max_patches=10000
max_claims=5

aws_error() {
  # Keep the full AWS error in the log, including any continuation lines.
  echo "AWS said:"
  cat "$work/aws.err"
}

# Read key $1 into file $2. Returns 1 when it is missing (S3 answers 403 for
# a missing key when the key cannot list the bucket); fails on anything else.
read_object() {
  if tool aws s3api get-object --bucket "$bucket" --key "$1" "$2" >/dev/null 2>"$work/aws.err"; then
    return 0
  fi
  grep -qE '\((403|404|AccessDenied|NoSuchKey|NotFound)\)' "$work/aws.err" ||
    { aws_error; fail "reading $1 failed"; }
  return 1
}

# Create key $1 from file $2. Returns 1 when the key exists; fails on
# anything else.
create_object() {
  if tool aws s3api put-object --bucket "$bucket" --key "$1" \
    --if-none-match '*' --body "$2" >/dev/null 2>"$work/aws.err"; then
    return 0
  fi
  grep -q 'PreconditionFailed\|(412)' "$work/aws.err" ||
    { aws_error; fail "publishing $1 failed"; }
  return 1
}

release_key() { echo "$bundles/releases/$1.json"; }

# Check the release record in file $1 is version $2's.
check_record() {
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -e --arg version "$2" --argjson major "$major" '
    .version == $version and .major == $major
    and (.sourceSha | type == "string" and test("^[0-9a-f]{40}$"))
    and (.digest | type == "string" and test("^[0-9a-f]{64}$"))
    and (.drvPath | type == "string" and test("^/nix/store/[^/]+\\.drv$"))
    and (.muppetApi | type == "number" and . >= 0 and . % 1 == 0)
    and (.packages | type == "object")
    ' "$1" >/dev/null || fail "$(release_key "$2") is not a valid release record"
}

# Point this derivation at version $1, unless something already does.
index_derivation() {
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -nS --arg drvPath "$drv" --arg version "$1" '{drvPath: $drvPath, version: $version}' \
    >"$work/derivation.json"
  create_object "$drv_key" "$work/derivation.json" || true
}

# This runtime is already released as version $1: say why and stop.
released_as() {
  index_derivation "$1"
  echo "Teammate runtime $SOURCE_SHA is already released as $1 ($2); nothing to publish"
  exit 0
}

drv=$(nix eval --raw .#macro-agent-runtime.drvPath)
[[ $drv =~ ^/nix/store/([^/]+)\.drv$ ]] || fail "unexpected derivation path $drv"
drv_key="$bundles/derivations/${BASH_REMATCH[1]}.json"
if read_object "$drv_key" "$work/derivation.json"; then
  echo "Teammate runtime $SOURCE_SHA is already released as $(jq -r .version "$work/derivation.json") (same derivation); nothing to build"
  exit 0
fi

# The releases of this major.minor, oldest first.
released=()
patch=$first_patch
while read_object "$(release_key "$major.$minor.$patch")" "$work/release-$patch.json"; do
  check_record "$work/release-$patch.json" "$major.$minor.$patch"
  released+=("$patch")
  patch=$((patch + 1))
  ((patch - first_patch < max_patches)) || fail "$major.$minor has more than $max_patches releases"
done

build_runtime_bundle
[[ $(jq -r .teammateVersion "$ARTIFACT_DIR/manifest.json") == "$package_version" ]] ||
  fail "the built runtime's @macro-inc/teammate is not version $package_version"

for released_patch in "${released[@]}"; do
  if [[ $(jq -r .digest "$work/release-$released_patch.json") == "$digest" ]]; then
    released_as "$major.$minor.$released_patch" "same archive digest"
  fi
done
if ((${#released[@]} > 0)); then
  # Another zstd can compress the same archive to other bytes: compare the
  # archive with the newest release's.
  latest=${released[-1]}
  latest_sha=$(jq -r .sourceSha "$work/release-$latest.json")
  read_object "$bundles/$latest_sha/runtime.tar.zst" "$work/latest.tar.zst" ||
    { aws_error; fail "the runtime released as $major.$minor.$latest from $latest_sha can't be read"; }
  tool zstd -q -d "$work/latest.tar.zst" -o "$work/latest.tar"
  if cmp --silent "$work/latest.tar" "$work/runtime.tar"; then
    released_as "$major.$minor.$latest" "same archive"
  fi
fi

publish_runtime_bundle
for ((claim = 0; claim < max_claims; claim++)); do
  version="$major.$minor.$patch"
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -S --arg version "$version" --argjson major "$major" --arg drvPath "$drv" '{
      version: $version, sourceSha: .version, digest: .digest,
      muppetApi: .muppetApi, major: $major, drvPath: $drvPath,
      packages: {teammate: .teammateVersion, muppet: .muppetVersion,
        sdk: .sdkVersion, observability: .observabilityVersion}
    }' "$ARTIFACT_DIR/manifest.json" >"$ARTIFACT_DIR/release.json"
  if create_object "$(release_key "$version")" "$ARTIFACT_DIR/release.json"; then
    index_derivation "$version"
    echo "Released teammate runtime $version from $SOURCE_SHA (SHA-256 $digest)"
    exit 0
  fi
  # Another run took this patch first.
  read_object "$(release_key "$version")" "$work/claimed.json" ||
    { aws_error; fail "$(release_key "$version") is published but can't be read"; }
  check_record "$work/claimed.json" "$version"
  if [[ $(jq -r .digest "$work/claimed.json") == "$digest" ]]; then
    released_as "$version" "another run released the same archive"
  fi
  echo "Patch $version was taken by another run; trying the next"
  patch=$((patch + 1))
done
fail "no free patch in $major.$minor after $max_claims attempts"
