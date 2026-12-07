# Connector: roll back a bad deploy

Get the connector service back to a working version after a deploy breaks it.
The service deploys through the repo's pipeline like every other service: a
merge to `main` deploys dev (`deploy_on_push.yml`), a release deploys prod
(`release-production.yml`), and `deploy-service-generic.yml` deploys one service
by hand. Each deploy is a `pulumi up` of `infra/stacks/connector-service`: it
builds the image, runs `connector_service migrate` as a one-off task, then
updates the Fargate service (stack README, "Migrations").

## When to use

- The deployment circuit breaker rolled a release back (the stack's
  failed-deployment alarm fired), or one of the alerts below fired right
  after a deploy.
- A deploy finished but the service misbehaves (5xx, failed connects, failed
  refreshes) and the previous version did not.

## Edge and service alerts

- **Public edge 5xx rate** (pages) and **public ALB 5xx spike**: `httpcode_elb_5xx`
  with no target 5xx means the ALB has no healthy task (see running tasks);
  target 5xx means the service answers 5xx: open APM for `service:connector-service`
  and the failing route.
- **Private API 5xx rate**: 503 is `Unavailable` (KMS, the database or a
  vendor's transport failing); look at `connector.call` spans' `outcome` and the
  KMS and database graphs before rolling back.
- **Running tasks below 2** (pages): `aws ecs describe-services` (below) shows
  why tasks stop (`events`, `stoppedReason` on the stopped tasks). Tasks that
  exit at boot are usually config (Doppler `connector-service`) or a migration
  the image doesn't know.
- **WAF blocked requests spike**: a scan or attack is blocked as designed;
  check the WAF log in Datadog (`aws-waf-logs-connector-service-<stack>`) for the
  rule and source. If a legitimate client is blocked (an authorization server
  fetching `/v1/oauth/client-metadata.json`), that rule needs a change in
  `infra/stacks/connector-service/public-edge.ts`; it is not a rollback.

## What the circuit breaker already does

The service has the deployment circuit breaker with rollback
(`infra/stacks/connector-service/service.ts`, `deploymentCircuitBreaker`) and
keeps 100% of its tasks during a deploy. A release whose tasks never get
healthy is rolled back by ECS to the last steady task definition. The
deploy's `pulumi up` still succeeds (it doesn't wait for a steady state:
`continueBeforeSteadyState`); the signal is the stack's ECS deployment-failure
alarm (`EcsDeploymentFailureAlarm`) and the service's events. A release that is healthy but wrong is not caught:
roll it back below.

```sh
STACK=dev   # or prod
export AWS_REGION=us-east-1
SERVICE=$(aws ecs list-services --cluster "cloud-storage-cluster-$STACK" --output text --query 'serviceArns[]' | tr '\t' '\n' | grep "/connector-service-$STACK")
aws ecs describe-services --cluster "cloud-storage-cluster-$STACK" --services "$SERVICE" \
  --query 'services[0].{deployments: deployments[].{status: status, rollout: rolloutState, taskDef: taskDefinition, running: runningCount}, events: events[:10].message}'
```

## Roll back

Migrations are forward-only. The binary applies `migrations/` at boot and in
the deploy's migration task with sqlx's migrator
(`crates/connector/connector/outbound/src/postgres.rs:29`), which refuses to
run when the database has a migration the binary doesn't know. So:

- **No migration since the last good version:** redeploy that version. Dev:
  revert the bad commit on `main` (a PR), and the merge deploys it. Prod: cut a
  release with the revert, with the approver's OK. For speed, deploy the last
  good ref directly, which the deploy workflow allows for any branch or tag:

  ```sh
  gh workflow run deploy-service-generic.yml --ref <last good tag or branch> \
    -f service=connector-service -f environment="$STACK"
  ```

  That ref's stack code is applied too: anything changed in
  `infra/stacks/connector-service` since then (key policies included) goes back
  with it. Compare first: `git diff <last good ref> HEAD -- infra/stacks/connector-service`.
- **A migration was applied since:** the old image can't run against the
  database: its migration task fails and the deploy stops before the service
  is touched (the bad version keeps serving), and its tasks would fail at boot.
  Roll forward instead: revert the code but keep the migration files, so the
  new binary knows every applied migration. Never delete or edit an applied
  migration. If the migration itself is the problem, write a new one that
  undoes it.

Prod deploys and releases need the approver's OK; dev doesn't.

## Verify

- `describe-services` above: one deployment, `rolloutState` `COMPLETED`,
  `runningCount` 2 or more, on the intended task definition.
- The Connector service dashboard (env template variable): edge and private
  5xx back to zero, "Running and desired tasks" at 2, `connector.call`
  outcomes `answered`.
- `curl -sS -o /dev/null -w '%{http_code}\n' https://<public hostname>/health`
  answers 200 (the stack's `publicHostnames`, once DNS points at the ALB; before
  that, the ALB's own name from the stack output `publicLoadBalancerDnsName`
  with `-H 'Host: <public hostname>' -k`).

## Undo

A rollback is a deploy: undo it by deploying the newer ref again the same way,
once it is fixed.
