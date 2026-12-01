#!/usr/bin/env bash
# What moving one dev teammate's repository to the thin template would do,
# without changing it: clones the repository read-only and runs
# packages/teammate/migrate/thin.ts on the clone.
#
#   MACRO_DEV_API_KEY=... tooling/scripts/teammate-thin-dry-run.sh <agent user id> [--diff]
#
# The key is a dev Macro API key of an admin or owner of the teammate's team
# (agent_git lets them read, never push). It is read from the environment and
# handed to git through GIT_CONFIG_* so it never appears on a command line.
set -euo pipefail

agent=${1:?usage: MACRO_DEV_API_KEY=... $0 <agent user id> [--diff]}
shift
: "${MACRO_DEV_API_KEY:?set MACRO_DEV_API_KEY to a dev Macro API key of a team admin}"

root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# AgentGitServiceUrl's dev value (crates/macro_service_urls).
encoded=$(jq -rn --arg id "$agent" '$id | @uri')
GIT_CONFIG_COUNT=1 \
  GIT_CONFIG_KEY_0=http.extraHeader \
  GIT_CONFIG_VALUE_0="x-macro-user-api-key: $MACRO_DEV_API_KEY" \
  git clone --quiet --bare "https://dev-gateway.macro.com/agent-git/$encoded.git" "$work/repository.git"

bun "$root/packages/teammate/migrate/thin.ts" "$work/repository.git" "$@"
