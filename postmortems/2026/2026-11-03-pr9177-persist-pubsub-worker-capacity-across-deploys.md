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
source: enriched
---

# fix(email): persist pubsub worker capacity across deploys

[#9177](https://github.com/macro-inc/macro/pull/9177), merged 2026-11-03.

## Symptom

Deploying the email workers could reset capacity to five tasks during a backfill recovery.

## Root cause

The email-service stack used a hardcoded desired count instead of the intended stack capacity.

## Fix

The stack reads desired task count and autoscaling bounds from required configuration. It validates that all three values are positive integers and that the desired count is within bounds.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
