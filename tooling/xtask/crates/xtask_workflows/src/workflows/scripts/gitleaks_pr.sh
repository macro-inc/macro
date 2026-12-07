set -euo pipefail

# `PR CI` checks out the PR's merge commit: its first parent is the base, its
# second the PR head. The checkout holds only those three commits; deepen it
# until the base and the head share history, so `base..head` lists exactly the
# PR's commits. Without a merge-base the range is unknown: fail rather than
# scan too little.
base=$(git rev-parse HEAD^1)
head=$(git rev-parse HEAD^2)
found=false
for deepen in 0 200 2000; do
  if [ "$deepen" -gt 0 ]; then
    echo "No merge-base of the base and the PR head yet; deepening history by ${deepen}"
    git fetch --no-tags --deepen="$deepen" origin "$GITHUB_SHA" || break
  fi
  if git merge-base "$base" "$head" > /dev/null; then
    found=true
    break
  fi
done
if [ "$found" != true ]; then
  echo "::error::No merge-base of $base and $head within 2200 commits; can't tell which commits the PR adds"
  exit 1
fi

echo "Scanning $(git rev-list --count "$base..$head") commit(s): $base..$head"
gitleaks git --no-banner --redact --verbose --config .gitleaks.toml \
  --log-opts="$base..$head" .
