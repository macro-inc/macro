set -euo pipefail
[[ $ENVIRONMENT =~ ^(dev|prod)$ && $GITHUB_REF == refs/heads/main ]] || {
  echo 'Runtime rollout only accepts a dispatch from main to dev or prod' >&2
  exit 1
}
[[ $SOURCE_SHA =~ ^[0-9a-f]{40}$ ]] || {
  echo 'Supply one full main commit SHA' >&2
  exit 1
}
[[ $COMPUTER =~ ^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$ ]] || {
  echo 'Supply a single computer id' >&2
  exit 1
}
# Prod only for a repository admin or maintainer (`role_name`: the legacy
# `permission` field reports maintain as write).
if [[ $ENVIRONMENT == prod ]]; then
  [[ $GITHUB_EVENT_NAME == workflow_dispatch ]] || {
    echo 'A prod rollout is only dispatched by hand' >&2
    exit 1
  }
  role=$(gh api "repos/$GITHUB_REPOSITORY/collaborators/$GITHUB_ACTOR/permission" -q .role_name)
  [[ $role == admin || $role == maintain ]] || {
    echo "A prod rollout needs a repository admin or maintainer; $GITHUB_ACTOR is $role" >&2
    exit 1
  }
fi
git cat-file -e "$SOURCE_SHA^{commit}"
git merge-base --is-ancestor "$SOURCE_SHA" "$GITHUB_SHA"
