set -euo pipefail

# Builds the CEF minimal distribution named in cef-codecs.json for one Mac
# architecture (CEF_ARCH: aarch64 or x86_64) with H.264, HEVC, and AAC decoders,
# and publishes it as a prerelease asset. The CEF CDN builds leave those codecs
# out, so the macOS app could not play most videos.
manifest=apps/web/tauri/desktop-cef/cef-codecs.json
case "${CEF_ARCH:?}" in
  aarch64) automate_arch=--arm64-build gn_arch=arm64 cef_platform=macosarm64 ;;
  # Chromium cross-compiles x64 on Apple silicon, but CEF's gn_args.py only
  # writes the x64 configuration on an arm64 Mac when asked to.
  x86_64)
    automate_arch=--x64-build gn_arch=x64 cef_platform=macosx64
    export CEF_ENABLE_AMD64=1
    ;;
  *)
    echo "Unknown CEF_ARCH $CEF_ARCH" >&2
    exit 1
    ;;
esac
# Generate only the configuration this job builds.
export GN_OUT_CONFIGS="Release_GN_$gn_arch"
cef_version=$(jq -er .cefVersion "$manifest")
cef_commit=$(jq -er .cefCommit "$manifest")
chromium_branch=$(jq -er .chromiumBranch "$manifest")
release_tag=$(jq -er .releaseTag "$manifest")
if [[ ! "$release_tag" =~ ^[a-zA-Z0-9][a-zA-Z0-9._-]*$ ]]; then
  echo "Invalid CEF release tag: $release_tag" >&2
  exit 1
fi
if [ -n "${GITHUB_OUTPUT:-}" ]; then
  printf 'release_tag=%s\nbuilt=false\n' "$release_tag" >> "$GITHUB_OUTPUT"
fi
# An architecture without an entry has no codec build yet.
listed=$(jq -r --arg arch "$CEF_ARCH" '.assets | has($arch)' "$manifest")
if [ "$listed" != true ]; then
  echo "$manifest lists no $CEF_ARCH asset; nothing to build."
  exit 0
fi
asset=$(jq -er --arg arch "$CEF_ARCH" '.assets[$arch].asset' "$manifest")
if [[ ! "$asset" =~ ^cef_binary_[a-zA-Z0-9._+-]+\.tar\.bz2$ ]]; then
  echo "Invalid CEF archive name: $asset" >&2
  exit 1
fi
pinned_sha256() {
  jq -er --arg arch "$CEF_ARCH" '.assets[$arch].sha256 | select(test("^[a-f0-9]{64}$"))' "$manifest"
}
# Every architecture publishes to one release, so a shared name would find the
# other architecture's asset below and never build this one.
shared=$(jq -r '[.assets[].asset] | group_by(.) | map(select(length > 1)[0]) | .[]' "$manifest")
if [ -n "$shared" ]; then
  echo "$manifest names $shared for more than one architecture" >&2
  exit 1
fi

# Only a completed upload counts: a failed one can leave an empty asset in the
# starter state, which the upload below replaces. Read the list before
# matching: under pipefail, `grep -q` exiting early can fail the pipe and send
# a published asset to a day-long rebuild.
published=$(gh release view "$release_tag" --repo "$GITHUB_REPOSITORY" --json assets --jq '.assets[] | select(.state == "uploaded") | .name' 2>/dev/null || true)
if grep -qxF "$asset" <<< "$published"; then
  echo "$release_tag already has $asset; nothing to build."
  # PRs can publish the GitHub asset before the pin reaches main. Stage those
  # same bytes on the gated main dispatch so they can reach S3 as well.
  if [ "${STAGE_RELEASE_ASSET:-false}" = true ]; then
    if ! expected=$(pinned_sha256); then
      echo "No pinned SHA-256 for $asset in $manifest" >&2
      exit 1
    fi
    mkdir -p "$RUNNER_TEMP/out"
    gh release download "$release_tag" --repo "$GITHUB_REPOSITORY" \
      --pattern "$asset" --dir "$RUNNER_TEMP/out" --clobber
    actual=$(shasum -a 256 "$RUNNER_TEMP/out/$asset" | awk '{print $1}')
    if [ "$actual" != "$expected" ]; then
      echo "SHA-256 mismatch for $asset" >&2
      exit 1
    fi
    if [ -n "${GITHUB_OUTPUT:-}" ]; then
      echo "built=true" >> "$GITHUB_OUTPUT"
    fi
  fi
  exit 0
fi

if [ "$(uname -m)" != "arm64" ]; then
  echo "CEF codec builds must run on an arm64 runner, got $(uname -m)" >&2
  exit 1
fi

work="$RUNNER_TEMP/cef"
mkdir -p "$work"
df -h "$work"
free_gb=$(df -g "$work" | awk 'NR==2 {print $4}')
if [ "$free_gb" -lt 120 ]; then
  echo "Need at least 120 GB free to check out and build Chromium; $work has ${free_gb} GB." >&2
  exit 1
fi

xcode=$(find /Applications -maxdepth 1 -name 'Xcode*.app' | sort -V | tail -1)
sudo xcode-select -s "$xcode/Contents/Developer"
xcodebuild -version

curl -fsSL --retry 5 \
  "https://raw.githubusercontent.com/chromiumembedded/cef/$chromium_branch/tools/automate/automate-git.py" \
  -o "$work/automate-git.py"

export GN_DEFINES="is_official_build=true proprietary_codecs=true ffmpeg_branding=Chrome chrome_pgo_phase=0 symbol_level=0"
export CEF_ARCHIVE_FORMAT=tar.bz2
# make_distrib copies the macOS framework out of cefclient.app, so building
# only cefsimple yields an archive with headers but no framework.
python3 "$work/automate-git.py" \
  --download-dir="$work/code" \
  --depot-tools-dir="$work/depot_tools" \
  --branch="$chromium_branch" \
  --checkout="$cef_commit" \
  "$automate_arch" \
  --no-debug-build \
  --minimal-distrib-only \
  --no-distrib-docs \
  --no-chromium-history \
  --build-target=cefclient

distrib="$work/code/chromium/src/cef/binary_distrib"
built="$distrib/cef_binary_${cef_version}_${cef_platform}_minimal.tar.bz2"
if [ ! -f "$built" ]; then
  echo "Expected $built; the CEF checkout produced:" >&2
  ls -la "$distrib" >&2
  exit 1
fi

gn_args="$work/code/chromium/src/out/Release_GN_${gn_arch}/args.gn"
# args.gn has no spaces around '='; tolerate either form.
for arg in 'proprietary_codecs *= *true' 'ffmpeg_branding *= *"Chrome"'; do
  if ! grep -qE "^$arg$" "$gn_args"; then
    echo "Release build is missing '$arg' in $gn_args" >&2
    cat "$gn_args" >&2
    exit 1
  fi
done

framework="Release/Chromium Embedded Framework.framework/Chromium Embedded Framework"
listing=$(tar -tjf "$built")
if ! grep -qF "/$framework" <<<"$listing"; then
  echo "$built has no $framework" >&2
  exit 1
fi

mkdir -p "$RUNNER_TEMP/out"
cp "$built" "$RUNNER_TEMP/out/$asset"
sha256=$(shasum -a 256 "$RUNNER_TEMP/out/$asset" | awk '{print $1}')

# Both architectures publish to one release. Whichever finishes first creates
# it; the other finds it already there.
if ! gh release view "$release_tag" --repo "$GITHUB_REPOSITORY" >/dev/null 2>&1; then
  gh release create "$release_tag" --repo "$GITHUB_REPOSITORY" \
    --target "$TARGET_SHA" --prerelease --latest=false \
    --title "CEF $cef_version with proprietary codecs (macOS)" \
    --notes "Minimal CEF distributions for the macOS desktop app, built with proprietary_codecs=true and ffmpeg_branding=Chrome. Each asset's sha256 is pinned in apps/web/tauri/desktop-cef/cef-codecs.json." ||
    gh release view "$release_tag" --repo "$GITHUB_REPOSITORY" >/dev/null
fi
gh release upload "$release_tag" "$RUNNER_TEMP/out/$asset" --repo "$GITHUB_REPOSITORY" --clobber

{
  echo "### CEF with proprietary codecs ($CEF_ARCH)"
  echo
  echo "- Release: \`$release_tag\`"
  echo "- Asset: \`$asset\`"
  echo "- sha256: \`$sha256\`"
  echo
  echo "Set \`assets.$CEF_ARCH.sha256\` in \`$manifest\` to this value."
} >> "$GITHUB_STEP_SUMMARY"

# A new GitHub asset may be needed to establish the pin. Only publish to the
# immutable S3 key after the manifest identifies the exact bytes to serve.
if [ "${STAGE_RELEASE_ASSET:-false}" = true ] && [ "$sha256" != "$(pinned_sha256 || true)" ]; then
  echo "Pin SHA-256 for $asset in $manifest before publishing it to S3."
elif [ -n "${GITHUB_OUTPUT:-}" ]; then
  echo "built=true" >> "$GITHUB_OUTPUT"
fi
