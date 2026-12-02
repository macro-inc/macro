# Release the guest image main's tip builds, unless it is already the newest
# release of its major.minor. nix/macro-box/version.json owns major.minor; a
# release takes the next patch (the version as written for the first release
# of a major.minor), so patches are contiguous and a revert is released
# again, as the newest. Every object is created once and never overwritten:
#   firecracker-images/macro-box/<version>/<sha256>-<name>.zst  the files
#   firecracker-images/macro-box/<version>/files.json           their digests, as the
#                                                                image rollout reads them
#   firecracker-images/releases/<version>.json                  the release
# The deploy key can't list the bucket, so the newest patch is found by
# probing keys (O(log n) reads). Never delete or edit a release record: the
# search assumes contiguous patches, and without the list permission S3 can't
# tell a missing key from a denied one. The workflow writes no database and
# stages nothing: hosts stage an image once a release channel wants it.
set -euo pipefail

fail() {
  echo "::error::$1" >&2
  exit 1
}

[[ ${GITHUB_REF:-} == refs/heads/main ]] || fail "guest image releases are published only from main, not ${GITHUB_REF:-an unknown ref}"
SOURCE_SHA=$(git rev-parse HEAD)
[[ $SOURCE_SHA == "${GITHUB_SHA:-}" ]] || fail "checked out $SOURCE_SHA, not the workflow's commit ${GITHUB_SHA:-}"

# s3://<bucket>?region=<region>
[[ ${NIX_CACHE_URL:-} =~ ^s3://([a-z0-9.-]+)\?(.*\&)?region=([a-z0-9-]+) ]] ||
  fail "the NIX_CACHE_URL repository variable is not an s3:// URL with a region"
bucket=${BASH_REMATCH[1]}
export AWS_DEFAULT_REGION=${BASH_REMATCH[3]}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Resolve the tools once: a run can make dozens of bucket calls.
# shellcheck disable=SC2016 # the inner shell expands $PATH
tool_path=$(nix shell --inputs-from . nixpkgs#awscli2 nixpkgs#zstd nixpkgs#jq -c bash -c 'printf %s "$PATH"')
tool() { PATH=$tool_path command "$@"; }
jq() { tool jq "$@"; }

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
  fail "$SOURCE_SHA is not on main; guest image releases come only from main's history"

image_version=$(jq -r .version nix/macro-box/version.json)
[[ $image_version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
  fail "nix/macro-box/version.json: \"version\" $image_version must be major.minor.patch"
major=${BASH_REMATCH[1]}
minor=${BASH_REMATCH[2]}
first_patch=${BASH_REMATCH[3]}
# The teammate runtime the image bakes: its major is the runtime major the
# image's agents can take, which picks the channels that follow it.
runtime_version=$(jq -r .version packages/teammate/package.json)
[[ $runtime_version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
  fail "packages/teammate/package.json: \"version\" $runtime_version must be major.minor.patch"
# The most patches a major.minor holds, and the most this run tries to claim.
max_patches=100000
max_claims=5
names=(vmlinux rootfs.ext4 boot_args)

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

release_key() { echo "firecracker-images/releases/$1.json"; }
files_prefix() { echo "firecracker-images/macro-box/$1"; }

# Check the release record in file $1 is version $2's.
check_record() {
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -e --arg version "$2" '
    .version == $version
    and (.sourceSha | type == "string" and test("^[0-9a-f]{40}$"))
    and (.drvPath | type == "string" and test("^/nix/store/[^/]+\\.drv$"))
    and (.runtimeVersion | type == "string" and test("^[0-9]+\\.[0-9]+\\.[0-9]+$"))
    and (.files | type == "array")
    and ((.files | map(.name) | sort) == ["boot_args", "rootfs.ext4", "vmlinux"])
    and all(.files[]; (.sha256 | type == "string" and test("^[0-9a-f]{64}$"))
      and (.bytes | type == "number" and . > 0 and . % 1 == 0))
    ' "$1" >/dev/null || fail "$(release_key "$2") is not a valid release record"
}

# This image is already the newest release, $1: say why and stop.
released_as() {
  echo "Guest image $SOURCE_SHA is already the newest release of $major.$minor, $1 ($2); nothing to publish"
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

# Commit $1 released patch $2. Patches follow history: a re-run of an old
# run would publish an older image as a newer patch.
check_descends() {
  descends_from "$1" "$SOURCE_SHA" ||
    fail "$SOURCE_SHA is not a descendant of $1, which released $major.$minor.$2; an old run can't release after a newer one. Dispatch this workflow from main to release main's tip"
}

drv=$(nix eval --raw .#macro-box-firecracker.drvPath)
[[ $drv =~ ^/nix/store/[^/]+\.drv$ ]] || fail "unexpected derivation path $drv"

newest=$(newest_patch)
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

[ -e "${KVM_DEVICE:-/dev/kvm}" ] || fail "this runner has no /dev/kvm; the image's disk build needs it"
nix build --print-build-logs --out-link "$work/image" .#macro-box-firecracker

entries=()
for name in "${names[@]}"; do
  file="$work/image/$name"
  sha256=$(sha256sum "$file" | cut -d' ' -f1)
  bytes=$(stat -L -c %s "$file")
  entries+=("{\"name\":\"$name\",\"sha256\":\"$sha256\",\"bytes\":$bytes}")
  echo "$name: $bytes bytes, sha256 $sha256"
done
files=$(IFS=,; echo "[${entries[*]}]")
jq -S . <<<"$files" >"$work/files.json"

if [[ -n $newest ]] &&
  [[ $(jq -cS '.files | sort_by(.name)' "$work/release-$newest.json") == "$(jq -cS 'sort_by(.name)' "$work/files.json")" ]]; then
  released_as "$major.$minor.$newest" "same files"
fi

# Compress once; every claim uploads the same bytes.
for name in "${names[@]}"; do
  # Nix exposes the kernel and system disk as symlinks. Shell redirection
  # opens their contents before passing them to zstd.
  tool zstd --no-progress -T0 -10 -c <"$work/image/$name" >"$work/$name.zst" ||
    fail "compressing $name failed"
done

# Write and check version $1's record, as it will be created.
make_record() {
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -S --arg version "$1" --arg sourceSha "$SOURCE_SHA" --arg drvPath "$drv" \
    --arg runtimeVersion "$runtime_version" \
    '{version: $version, sourceSha: $sourceSha, drvPath: $drvPath,
      runtimeVersion: $runtimeVersion, files: .}' "$work/files.json" >"$work/release.json"
  check_record "$work/release.json" "$1"
  # shellcheck disable=SC2016 # $source_sha is jq's, not the shell's
  jq -S --arg source_sha "$SOURCE_SHA" '{source_sha: $source_sha, files: .}' \
    "$work/files.json" >"$work/manifest.json"
}

# Upload the files under version $1. Each is named by the SHA-256 of the
# uncompressed file, so a retry writes the same key with the same contents.
upload_files() {
  local prefix sha256
  prefix=$(files_prefix "$1")
  for name in "${names[@]}"; do
    # shellcheck disable=SC2016 # $name is jq's, not the shell's
    sha256=$(jq -r --arg name "$name" '.[] | select(.name == $name) | .sha256' "$work/files.json")
    tool aws s3 cp --only-show-errors "$work/$name.zst" "s3://$bucket/$prefix/$sha256-$name.zst" \
      2>"$work/aws.err" || { aws_error; fail "uploading $name failed"; }
  done
  # The image rollout's manifest, so a computer can be pinned to this
  # version by hand. Another run's files under a taken patch keep theirs.
  create_object "$prefix/files.json" "$work/manifest.json" || true
}

for ((claim = 0; claim < max_claims; claim++)); do
  version="$major.$minor.$patch"
  make_record "$version"
  upload_files "$version"
  if create_object "$(release_key "$version")" "$work/release.json"; then
    echo "Released guest image $version (macro-box/$version) from $SOURCE_SHA, baking teammate runtime $runtime_version"
    exit 0
  fi
  # Another run took this patch first.
  read_object "$(release_key "$version")" "$work/claimed.json" ||
    { aws_error; fail "$(release_key "$version") is published but can't be read"; }
  check_record "$work/claimed.json" "$version"
  if [[ $(jq -cS '.files | sort_by(.name)' "$work/claimed.json") == "$(jq -cS 'sort_by(.name)' "$work/files.json")" ]]; then
    released_as "$version" "another run released the same files"
  fi
  check_descends "$(jq -r .sourceSha "$work/claimed.json")" "$patch"
  echo "Patch $version was taken by another run; trying the next"
  patch=$((patch + 1))
done
fail "no free patch in $major.$minor after $max_claims attempts"
