#!/usr/bin/env bash
# deploy.sh <dev|prod>: preview and apply one stack, then fail unless the new task
# is the one serving. Run from infra/stacks/macro-connect. The circuit breaker
# can leave the service stable on the old task, so a stable service alone proves
# nothing.
set -euo pipefail

stack=macro-inc/macro-connect/$1

pulumi preview --stack "$stack" --diff --non-interactive --color never
pulumi up --stack "$stack" --yes --skip-preview --non-interactive --color never \
  --message "$(git log -1 --format=%s)"

output() { pulumi stack output "$1" --stack "$stack"; }
cluster=$(output clusterArn)
service=$(output serviceArn)
want=$(output taskDefinitionArn)
url=$(output connectUrl)

aws ecs wait services-stable --cluster "$cluster" --services "$service"
serving=$(aws ecs describe-services --cluster "$cluster" --services "$service" \
  --query 'services[0].deployments[?status==`PRIMARY`].taskDefinition | [0]' --output text)
if [[ $serving != "$want" ]]; then
  echo "$1 is serving $serving, wanted $want" >&2
  exit 1
fi

curl --fail --silent --show-error --output /dev/null "$url/health"
curl --fail --silent --show-error --output /dev/null "$url/v1/catalog"
# The public catalog, JSON and page, must be the registry at this commit.
bun ../../../connect/tooling/catalog-sync.ts "$url" --stack "$1"
echo "$1 serves $(git rev-parse --short HEAD) at $url"
