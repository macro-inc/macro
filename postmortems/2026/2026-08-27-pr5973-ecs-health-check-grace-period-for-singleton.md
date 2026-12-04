---
pr: 5973
title: "fix(agent-harness): ECS health-check grace period for singleton deploys"
date: 2026-08-27
area: "agent-harness"
crates: []
paths:
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
severity: internal
source: backfilled
---

# fix(agent-harness): ECS health-check grace period for singleton deploys

[#5973](https://github.com/macro-inc/macro/pull/5973), merged 2026-08-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Huge TODO here, but agent harness service is a singleton that takes 2-3 minutes to deploy and the healthchck isn't long enough. We will make it scale horizontally SOON.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
