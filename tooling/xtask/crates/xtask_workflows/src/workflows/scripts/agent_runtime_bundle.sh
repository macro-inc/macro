# Shared by the Agent runtime rollout and the Teammate runtime release, each
# of which embeds it before its own script. Build `.#macro-agent-runtime` at
# the checked-out commit and publish it to the Nix cache bucket as the
# immutable bundle agent-runtime-bundles/<SOURCE_SHA>/{runtime.tar.zst,
# manifest.json}. Reads NIX_CACHE_URL and ARTIFACT_DIR; the functions read
# SOURCE_SHA.
set -euo pipefail

fail() {
  echo "::error::$1" >&2
  exit 1
}

# s3://<bucket>?region=<region>
[[ ${NIX_CACHE_URL:-} =~ ^s3://([a-z0-9.-]+)\?(.*\&)?region=([a-z0-9-]+) ]] ||
  fail "the NIX_CACHE_URL repository variable is not an s3:// URL with a region"
bucket=${BASH_REMATCH[1]}
export AWS_DEFAULT_REGION=${BASH_REMATCH[3]}
bundles=agent-runtime-bundles
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Resolve the tools once: a run can make hundreds of bucket calls.
# shellcheck disable=SC2016 # the inner shell expands $PATH
tool_path=$(nix shell --inputs-from . nixpkgs#awscli2 nixpkgs#zstd nixpkgs#jq -c bash -c 'printf %s "$PATH"')
tool() { PATH=$tool_path command "$@"; }
jq() { tool jq "$@"; }

# Build and pack the runtime into $work/runtime.tar{,.zst}, set `digest` to
# the archive's SHA-256 and write $ARTIFACT_DIR/manifest.json.
build_runtime_bundle() {
  nix build --print-build-logs --out-link "$work/runtime" .#macro-agent-runtime
  tar --hard-dereference --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    -C "$work/runtime" -cf "$work/runtime.tar" bun.lock template.json node_modules transpiler-cache
  tool zstd -q -T1 -10 "$work/runtime.tar" -o "$work/runtime.tar.zst"
  digest=$(sha256sum "$work/runtime.tar.zst" | cut -d' ' -f1)
  mkdir -p "$ARTIFACT_DIR"
  local modules="$work/runtime/node_modules/@macro-inc"
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -nS --arg version "$SOURCE_SHA" --arg digest "$digest" \
    --slurpfile teammate "$modules/teammate/package.json" \
    --slurpfile muppet "$modules/muppet/package.json" \
    --slurpfile sdk "$modules/sdk/package.json" \
    --slurpfile observability "$modules/observability/package.json" \
    '{version: $version, digest: $digest, muppetApi: $muppet[0].apiLevel,
      teammateVersion: $teammate[0].version, teammateMuppetApi: $teammate[0].muppetApi,
      muppetVersion: $muppet[0].version, sdkVersion: $sdk[0].version,
      observabilityVersion: $observability[0].version}' >"$ARTIFACT_DIR/manifest.json"
}

# Create the bucket key $2 from the file $1. The key cannot be overwritten:
# a retry succeeds only if the bytes already there are exactly the same.
put_immutable() {
  local path=$1 key=$2
  if tool aws s3api put-object --bucket "$bucket" --key "$key" \
    --if-none-match '*' --body "$path" >/dev/null; then
    return
  fi
  tool aws s3api get-object --bucket "$bucket" --key "$key" "$work/published" >/dev/null
  cmp --silent "$work/published" "$path" || fail "$key is already published with different bytes"
}

# Publish what build_runtime_bundle made, under $SOURCE_SHA.
publish_runtime_bundle() {
  put_immutable "$work/runtime.tar.zst" "$bundles/$SOURCE_SHA/runtime.tar.zst"
  put_immutable "$ARTIFACT_DIR/manifest.json" "$bundles/$SOURCE_SHA/manifest.json"
  echo "Published runtime $SOURCE_SHA (SHA-256 $digest)"
}
