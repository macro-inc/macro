#!/usr/bin/env bash
# Runs `connector_service migrate` as a one-off Fargate task of the release's
# image and waits for it, so the deploy fails (and the service keeps its old
# tasks) unless the migration exits 0. Pulumi runs this before it updates the
# service; see README.md "Migrations".
#
# Environment: CLUSTER (cluster ARN or name), TASK_DEFINITION (ARN),
# CONTAINER (the migration container's name), SUBNETS (comma-separated),
# SECURITY_GROUP, TIMEOUT_SECONDS, AWS_REGION.
set -euo pipefail
: "${CLUSTER:?}" "${TASK_DEFINITION:?}" "${CONTAINER:?}" "${SUBNETS:?}" \
  "${SECURITY_GROUP:?}" "${TIMEOUT_SECONDS:?}" "${AWS_REGION:?}"

network="awsvpcConfiguration={subnets=[${SUBNETS}],securityGroups=[${SECURITY_GROUP}],assignPublicIp=DISABLED}"
# Only the AWS CLI: no jq on every runner.
task=$(aws ecs run-task \
  --cluster "$CLUSTER" \
  --task-definition "$TASK_DEFINITION" \
  --launch-type FARGATE \
  --count 1 \
  --started-by pulumi-migrate \
  --network-configuration "$network" \
  --query 'tasks[0].taskArn' --output text)
if [ -z "$task" ] || [ "$task" = "None" ]; then
  echo "The migration task did not start (see ECS run-task failures above)." >&2
  exit 1
fi
echo "Started migration task ${task}."

deadline=$((SECONDS + TIMEOUT_SECONDS))
while :; do
  status=$(aws ecs describe-tasks --cluster "$CLUSTER" --tasks "$task" \
    --query 'tasks[0].lastStatus' --output text)
  if [ "$status" = "STOPPED" ]; then
    break
  fi
  if [ "$SECONDS" -ge "$deadline" ]; then
    echo "The migration task is still ${status} after ${TIMEOUT_SECONDS}s; stopping it." >&2
    aws ecs stop-task --cluster "$CLUSTER" --task "$task" \
      --reason "migration timed out" > /dev/null
    exit 1
  fi
  sleep 10
done

exit_code=$(aws ecs describe-tasks --cluster "$CLUSTER" --tasks "$task" \
  --query "tasks[0].containers[?name=='${CONTAINER}'] | [0].exitCode" --output text)
if [ "$exit_code" != "0" ]; then
  echo "The migration failed (exit code ${exit_code}):" >&2
  aws ecs describe-tasks --cluster "$CLUSTER" --tasks "$task" \
    --query "tasks[0].{task: stoppedReason, container: containers[?name=='${CONTAINER}'] | [0].reason}" \
    --output text >&2
  echo "Its output is in the migration log group (README.md \"Migrations\")." >&2
  exit 1
fi
echo "Migration task ${task} exited 0."
