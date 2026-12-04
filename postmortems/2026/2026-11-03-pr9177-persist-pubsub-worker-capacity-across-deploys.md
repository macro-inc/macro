---
pr: 9177
title: "fix(email): persist pubsub worker capacity across deploys"
date: 2026-11-03
area: "email"
crates: []
paths:
  - "infra/stacks/email-service/AGENTS.md"
  - "infra/stacks/email-service/CLAUDE.md"
  - "infra/stacks/email-service/Pulumi.dev.yaml"
  - "infra/stacks/email-service/Pulumi.prod.yaml"
  - "infra/stacks/email-service/pubsub_workers.ts"
severity: internal
source: backfilled
---

# fix(email): persist pubsub worker capacity across deploys

[#9177](https://github.com/macro-inc/macro/pull/9177), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Email worker deployments can reset capacity to a hardcoded desired count of five, undoing operational scaling during backfill recovery.

## Fix

- Read the desired ECS task count and autoscaling bounds from required Pulumi stack configuration, rejecting malformed, nonpositive, fractional, or inconsistent values.
- Pin production to 8 tasks and retain dev's desired count of 1 with autoscaling bounds of 1–2.
- Document that per-task concurrency comes from Doppler: 24 backfill workers per task gives 192 at steady state across 8 tasks. Rolling deployments can temporarily overlap old and new tasks. These tasks also consume other email queues and own database connection pools.
- Document that recovery capacity persists until the stack values are lowered; an empty queue does not trigger scale-down.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
