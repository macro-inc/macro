
# Runs after agent_runtime_bundle.sh, which the step embeds first.
# Release the runtime main's tip builds, unless it is already the newest
# release of its major.minor. packages/teammate's `version` owns
# major.minor; a release takes the next patch (the version as written for
# the first release of a major.minor), so patches are contiguous and a
# revert to an older runtime is released again, as the newest. Every object
# is created once and never overwritten:
#   agent-runtime-bundles/<sha>/{runtime.tar.zst,manifest.json}  the bundle
#   agent-runtime-bundles/releases/<version>.json                its release
#   agent-runtime-bundles/contracts/<major>.json                 the major's template contract
# The deploy key can't list the bucket, so the newest patch is found by
# probing keys (O(log n) reads). Never delete or edit a release record or a
# contract: the search assumes contiguous patches, and without the list
# permission S3 can't tell a missing key from a denied one.

[[ ${GITHUB_REF:-} == refs/heads/main ]] || fail "teammate runtime releases are published only from main, not ${GITHUB_REF:-an unknown ref}"
SOURCE_SHA=$(git rev-parse HEAD)
[[ $SOURCE_SHA == "${GITHUB_SHA:-}" ]] || fail "checked out $SOURCE_SHA, not the workflow's commit ${GITHUB_SHA:-}"

# Whether commit $2 is commit $1 or a descendant of it ($2 may be `main`),
# from GitHub's compare API.
descends_from() {
  local status
  status=$(curl -fsSL -H "Authorization: Bearer $GH_TOKEN" -H 'Accept: application/vnd.github+json' \
    "${GITHUB_API_URL:-https://api.github.com}/repos/$GITHUB_REPOSITORY/compare/$1...$2" |
    jq -r .status) || fail "comparing $1 with $2 failed"
  [[ $status == identical || $status == ahead ]]
}
descends_from "$SOURCE_SHA" main ||
  fail "$SOURCE_SHA is not on main; teammate runtime releases come only from main's history"

package_version=$(jq -r .version packages/teammate/package.json)
[[ $package_version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
  fail "packages/teammate/package.json: \"version\" $package_version must be major.minor.patch; releases publish no prereleases or build metadata"
major=${BASH_REMATCH[1]}
minor=${BASH_REMATCH[2]}
first_patch=${BASH_REMATCH[3]}
# The most patches a major.minor holds, and the most this run tries to claim.
max_patches=100000
max_claims=5

# What agents on the template depend on: the starter's dependency fields
# (the ones the guest updater compares) and the teammate's muppetApi.
template_contract=$(jq -ncS --slurpfile template packages/starter-agent/package.json \
  --slurpfile teammate packages/teammate/package.json '{
    template: ($template[0] | {dependencies, devDependencies, optionalDependencies,
      peerDependencies, workspaces, overrides}),
    muppetApi: $teammate[0].muppetApi}' | sha256sum | cut -d' ' -f1)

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
contract_key="$bundles/contracts/$major.json"

# Check the release record in file $1 is version $2's.
check_record() {
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -e --arg version "$2" --argjson major "$major" '
    .version == $version and .major == $major
    and (.sourceSha | type == "string" and test("^[0-9a-f]{40}$"))
    and (.digest | type == "string" and test("^[0-9a-f]{64}$"))
    and (.drvPath | type == "string" and test("^/nix/store/[^/]+\\.drv$"))
    and (.templateContract | type == "string" and test("^[0-9a-f]{64}$"))
    and (.muppetApi | type == "number" and . >= 0 and . % 1 == 0)
    and (.packages | type == "object")
    ' "$1" >/dev/null || fail "$(release_key "$2") is not a valid release record"
}

contract_changed() {
  fail "packages/teammate/package.json: the template contract changed without a major bump (major $major was released with another starter template dependency set or muppetApi); set \"version\" to $((major + 1)).0.0"
}

# Refuse a contract other than the one major $major was first released with.
check_contract() {
  read_object "$contract_key" "$work/contract.json" || return 0
  [[ $(jq -r .templateContract "$work/contract.json") == "$template_contract" ]] || contract_changed
}

# The contract object exists (its create got 412): it must be readable and
# match. Unlike the first check, an unreadable object is never "no contract".
require_contract() {
  read_object "$contract_key" "$work/contract.json" ||
    { aws_error; fail "$contract_key exists but can't be read"; }
  [[ $(jq -r .templateContract "$work/contract.json") == "$template_contract" ]] || contract_changed
}

# This runtime is already the newest release, $1: say why and stop.
released_as() {
  echo "Teammate runtime $SOURCE_SHA is already the newest release of $major.$minor, $1 ($2); nothing to publish"
  exit 0
}

# Patch $1 of this major.minor is released (its record read into a file).
released() {
  read_object "$(release_key "$major.$minor.$1")" "$work/release-$1.json"
}

# The newest patch of this major.minor, or nothing. Patches are contiguous
# from first_patch: gallop up, then bisect.
newest_patch() {
  released "$first_patch" || return 0
  local low=$first_patch step=1 high middle
  while released $((low + step)); do
    low=$((low + step))
    step=$((step * 2))
    ((step <= max_patches)) || fail "$major.$minor has more than $max_patches releases"
  done
  high=$((low + step))
  while ((high - low > 1)); do
    middle=$(((low + high) / 2))
    if released "$middle"; then low=$middle; else high=$middle; fi
  done
  echo "$low"
}

drv=$(nix eval --raw .#macro-agent-runtime.drvPath)
[[ $drv =~ ^/nix/store/[^/]+\.drv$ ]] || fail "unexpected derivation path $drv"
check_contract

newest=$(newest_patch)
# Commit $1 released patch $2. Patches follow history: a re-run of an old
# run would publish older code as a newer patch.
check_descends() {
  descends_from "$1" "$SOURCE_SHA" ||
    fail "$SOURCE_SHA is not a descendant of $1, which released $major.$minor.$2; an old run can't release after a newer one. Dispatch this workflow from main to release main's tip"
}

if [[ -n $newest ]]; then
  check_record "$work/release-$newest.json" "$major.$minor.$newest"
  check_descends "$(jq -r .sourceSha "$work/release-$newest.json")" "$newest"
  if [[ $(jq -r .drvPath "$work/release-$newest.json") == "$drv" ]]; then
    released_as "$major.$minor.$newest" "same derivation; nothing built"
  fi
  patch=$((newest + 1))
else
  patch=$first_patch
fi

build_runtime_bundle
[[ $(jq -r .teammateVersion "$ARTIFACT_DIR/manifest.json") == "$package_version" ]] ||
  fail "the built runtime's @macro-inc/teammate is not version $package_version"

if [[ -n $newest ]]; then
  if [[ $(jq -r .digest "$work/release-$newest.json") == "$digest" ]]; then
    released_as "$major.$minor.$newest" "same archive digest"
  fi
  # Another zstd can compress the same archive to other bytes: compare the
  # archives themselves.
  newest_sha=$(jq -r .sourceSha "$work/release-$newest.json")
  read_object "$bundles/$newest_sha/runtime.tar.zst" "$work/newest.tar.zst" ||
    { aws_error; fail "the runtime released as $major.$minor.$newest from $newest_sha can't be read"; }
  tool zstd -q -d "$work/newest.tar.zst" -o "$work/newest.tar"
  if cmp --silent "$work/newest.tar" "$work/runtime.tar"; then
    released_as "$major.$minor.$newest" "same archive"
  fi
fi

# Write and check version $1's record, as it will be created.
make_record() {
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -S --arg version "$1" --argjson major "$major" --arg drvPath "$drv" \
    --arg contract "$template_contract" '{
      version: $version, sourceSha: .version, digest: .digest,
      muppetApi: .muppetApi, major: $major, drvPath: $drvPath,
      templateContract: $contract,
      packages: {teammate: .teammateVersion, muppet: .muppetVersion,
        sdk: .sdkVersion, observability: .observabilityVersion}
    }' "$ARTIFACT_DIR/manifest.json" >"$ARTIFACT_DIR/release.json"
  check_record "$ARTIFACT_DIR/release.json" "$1"
}

# Nothing is written before the record is known to be valid.
make_record "$major.$minor.$patch"

publish_runtime_bundle
# shellcheck disable=SC2016 # the $names are jq's, not the shell's
jq -nS --argjson major "$major" --arg contract "$template_contract" \
  '{major: $major, templateContract: $contract}' >"$work/new-contract.json"
for ((claim = 0; claim < max_claims; claim++)); do
  version="$major.$minor.$patch"
  make_record "$version"
  # The first release of a major pins its template contract, just before
  # the release itself, so a failed run pins nothing.
  create_object "$contract_key" "$work/new-contract.json" || require_contract
  if create_object "$(release_key "$version")" "$ARTIFACT_DIR/release.json"; then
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
  check_descends "$(jq -r .sourceSha "$work/claimed.json")" "$patch"
  echo "Patch $version was taken by another run; trying the next"
  patch=$((patch + 1))
done
fail "no free patch in $major.$minor after $max_claims attempts"
