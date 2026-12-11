set -euo pipefail

# desktop-release.mjs needs only bun. The full dev shell is many gigabytes of
# toolchains: building it fills the hosted runner's disk and fails the feed for
# every platform.
release_script() {
  nix shell --inputs-from . nixpkgs#bun --command bun apps/web/scripts/desktop-release.mjs "$@"
}

release_script manifest release-artifacts "$RELEASE_TAG" "$RELEASE_REPOSITORY"

# Refuse to overwrite release assets: the manifest may already reference them.
# A failed publication can be resumed if every existing asset has identical bytes.
if ! gh release view "$RELEASE_TAG" --repo "$RELEASE_REPOSITORY" >/dev/null 2>&1; then
  gh release create "$RELEASE_TAG" --repo "$RELEASE_REPOSITORY" --verify-tag \
    --title "Macro $RELEASE_TAG" --notes "Desktop release $RELEASE_TAG" --latest=false
fi
work_dir=$(mktemp -d)
trap 'rm -rf "$work_dir"' EXIT
gh release view "$RELEASE_TAG" --repo "$RELEASE_REPOSITORY" --json assets > "$work_dir/release.json"
for file in release-artifacts/*; do
  name=$(basename "$file")
  # The mutable feed is published only after the immutable packages.
  [ "$name" != latest.json ] || continue
  if jq -e --arg name "$name" '.assets | any(.name == $name)' "$work_dir/release.json" >/dev/null; then
    gh release download "$RELEASE_TAG" --repo "$RELEASE_REPOSITORY" --pattern "$name" --dir "$work_dir"
    cmp "$file" "$work_dir/$name"
  else
    gh release upload "$RELEASE_TAG" "$file" --repo "$RELEASE_REPOSITORY"
  fi
done

# A dedicated prerelease hosts the mutable pointers: the update feed and, from the next step,
# the fixed-name installers. It never becomes the latest release, nor follows SDK/daemon tags.
if gh release view desktop-stable --repo "$RELEASE_REPOSITORY" --json assets > "$work_dir/channel.json"; then
  if jq -e '.assets | any(.name == "latest.json")' "$work_dir/channel.json" >/dev/null; then
    gh release download desktop-stable --repo "$RELEASE_REPOSITORY" --pattern latest.json --dir "$work_dir"
    result=0
    release_script newer release-artifacts/latest.json "$work_dir/latest.json" || result=$?
    if [ "$result" -eq 2 ]; then
      candidate_version=$(jq -er '.version' release-artifacts/latest.json)
      current_version=$(jq -er '.version' "$work_dir/latest.json")
      if [ "$candidate_version" != "$current_version" ]; then
        echo "A newer desktop release is already promoted."
        exit 0
      fi
      if cmp -s release-artifacts/latest.json "$work_dir/latest.json"; then
        # A previous attempt may have uploaded the feed but failed before
        # marking the versioned release as the latest download.
        gh release edit "$RELEASE_TAG" --repo "$RELEASE_REPOSITORY" --latest
        echo "Desktop release already promoted."
        exit 0
      fi
      # Each platform publishes on its own, so a rerun of a failed build or of
      # the Mac QA adds its platform to the feed this version already
      # published, and a rerun that did not rebuild a listed platform keeps
      # it. Allow only that: every platform both feeds list, and everything
      # else, must be unchanged.
      if ! jq -en --slurpfile new release-artifacts/latest.json --slurpfile old "$work_dir/latest.json" '
          $new[0] as $n | $old[0] as $o
          | ($n | del(.platforms)) == ($o | del(.platforms))
            and ($n.platforms | to_entries | all(. as $e | ($o.platforms[$e.key] // $e.value) == $e.value))' >/dev/null; then
        echo "Desktop update feed already has version $candidate_version with different content" >&2
        exit 1
      fi
      jq --slurpfile old "$work_dir/latest.json" '.platforms = ($old[0].platforms + .platforms)' \
        release-artifacts/latest.json > "$work_dir/merged.json"
      if jq -en --slurpfile merged "$work_dir/merged.json" --slurpfile old "$work_dir/latest.json" \
          '$merged[0] == $old[0]' >/dev/null; then
        # The download links step compares its feed with the promoted one byte for byte.
        cp "$work_dir/latest.json" release-artifacts/latest.json
        gh release edit "$RELEASE_TAG" --repo "$RELEASE_REPOSITORY" --latest
        echo "The promoted feed already lists every platform this run built."
        exit 0
      fi
      cp "$work_dir/merged.json" release-artifacts/latest.json
      echo "Adding platforms to the promoted feed of version $candidate_version."
      result=0
    fi
    [ "$result" -eq 0 ] || exit "$result"
  fi
else
  # Do not mistake an authentication/network error for an absent release.
  gh api --paginate --slurp "repos/$RELEASE_REPOSITORY/releases" > "$work_dir/releases.json"
  if jq -e '.[][] | select(.tag_name == "desktop-stable")' "$work_dir/releases.json" >/dev/null; then
    echo "Could not read the existing desktop update channel" >&2
    exit 1
  fi
  # --target accepts a branch or full commit SHA, not the versioned release tag.
  release_commit=$(git rev-parse --verify 'HEAD^{commit}')
  gh release create desktop-stable --repo "$RELEASE_REPOSITORY" --target "$release_commit" \
    --prerelease --latest=false --title "Desktop stable update feed" \
    --notes "Update feed and the current desktop installers. Download Macro at https://macro.com/download."
fi
gh release upload desktop-stable release-artifacts/latest.json --repo "$RELEASE_REPOSITORY" --clobber
gh release edit "$RELEASE_TAG" --repo "$RELEASE_REPOSITORY" --latest
