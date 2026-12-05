set -uo pipefail
# Push what this job built to the private binary cache, so the next image
# build substitutes it instead of building it again: also after a failed or
# timed-out build, which pushes the part it finished. Never fails the job.
if [[ -z "${NIX_CACHE_URL:-}" || -z "${NIX_CACHE_SIGNING_KEY:-}" ]]; then
  echo "nix cache not configured; skipping push"
  exit 0
fi
before="$RUNNER_TEMP/store-before"
if [[ ! -f $before ]]; then
  echo "no store snapshot from before the build; skipping push"
  exit 0
fi
if ! command -v jq >/dev/null; then
  echo "::warning::jq is missing; skipping the nix cache push"
  exit 0
fi
after="$RUNNER_TEMP/store-after"
nix path-info --all | sort >"$after"
# Built here (no signature from any cache: "ultimate"), not the image's own
# output, whose disk files are published to the image bucket instead.
image=$(realpath -e result-image 2>/dev/null || true)
comm -13 "$before" "$after" |
  nix path-info --json --stdin |
  jq -r 'if type == "array" then .[] | select(.ultimate) | .path
         else to_entries[] | select(.value.ultimate) | .key end' |
  { if [[ -n $image ]]; then grep -vxF "$image"; else cat; fi; } >"$RUNNER_TEMP/store-built" || true
count=$(wc -l <"$RUNNER_TEMP/store-built")
echo "pushing $count store paths this job built"
[[ $count -gt 0 ]] || exit 0
key="$RUNNER_TEMP/nix-cache-signing-key"
printf '%s\n' "$NIX_CACHE_SIGNING_KEY" >"$key"
sep='?'
[[ "$NIX_CACHE_URL" == *\?* ]] && sep='&'
nix copy --stdin --to "${NIX_CACHE_URL}${sep}secret-key=${key}" <"$RUNNER_TEMP/store-built" ||
  echo "::warning::nix cache push failed (non-fatal)"
rm -f "$key"
