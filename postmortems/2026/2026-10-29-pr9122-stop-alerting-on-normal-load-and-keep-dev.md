---
pr: 9122
title: "fix(monitoring): stop alerting on normal load and keep dev monitors out of on-call"
date: 2026-10-29
area: "monitoring"
crates: []
paths:
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/monitors/compute.ts"
  - "infra/stacks/monitoring/monitors/dynamodb.ts"
  - "infra/stacks/monitoring/monitors/graphql-soup.ts"
  - "infra/stacks/monitoring/monitors/logs.ts"
  - "infra/stacks/monitoring/monitors/notification-retention.ts"
  - "infra/stacks/monitoring/monitors/regressions.ts"
  - "infra/stacks/monitoring/monitors/rum.ts"
  - "infra/stacks/monitoring/monitors/ses.ts"
  - "infra/stacks/monitoring/monitors/whatsapp-session.ts"
  - "infra/stacks/monitoring/notify.ts"
  - "infra/stacks/monitoring/routing.test.ts"
  - "infra/stacks/observability/README.md"
severity: internal
source: enriched
---

# fix(monitoring): stop alerting on normal load and keep dev monitors out of on-call

[#9122](https://github.com/macro-inc/macro/pull/9122), merged 2026-10-29.

## Symptom

The on-call queue filled with production alerts on normal traffic and alerts from dev and staging monitors.

## Root cause

Some thresholds were below normal peaks, ECS CPU summed tasks across scale-out, and the common notification routing included non-production environments.

## Fix

Use per-task average CPU and retune CPU, DynamoDB read capacity, and gateway byte thresholds. Exclude browser spans from the internal error anomaly and make the monitoring notification helper suppress dev and staging alerts.

## How it was found

The PR body compares observed CPU, reads, and processed bytes with the previous alert thresholds.

## Prevention

No new regression test added.

## Prior art

None found.
