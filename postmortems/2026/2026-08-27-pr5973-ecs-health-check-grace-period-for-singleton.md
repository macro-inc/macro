---
pr: 5973
title: "fix(agent-harness): ECS health-check grace period for singleton deploys"
date: 2026-08-27
area: "agent-harness"
crates: []
paths:
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
severity: internal
source: enriched
---

# fix(agent-harness): ECS health-check grace period for singleton deploys

[#5973](https://github.com/macro-inc/macro/pull/5973), merged 2026-08-27.

## Symptom

Singleton agent harness replacements could fail ECS health checks before startup completed.

## Root cause

The service had no health-check grace period, and its HTTP listener started after database, AWS configuration and JWT setup. The load balancer could fail the target before it bound.

## Fix

Set `healthCheckGracePeriodSeconds` to 120 in `agent_harness_service.ts`. This gives the replacement task time to start accepting HTTP checks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
