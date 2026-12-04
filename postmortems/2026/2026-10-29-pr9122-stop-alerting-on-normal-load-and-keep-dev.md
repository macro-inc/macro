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
source: backfilled
---

# fix(monitoring): stop alerting on normal load and keep dev monitors out of on-call

[#9122](https://github.com/macro-inc/macro/pull/9122), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

After every alert started going through GoAlert, it filled with alerts nobody needed to act on: monitors firing on ordinary traffic, and dev and staging monitors opening alerts next to prod ones.

## Fix

- **ECS CPU**: average per task instead of summing a service's tasks. The sum crossed its threshold whenever a service scaled out. Thresholds are 80/90%; per-task averages peaked near 50%.
- **DynamoDB read capacity**: 40/60 units instead of 10/20. The busiest table peaks near 27 without throttling.
- **Gateway ALB processed bytes**: 6/8 GB per 15 minutes. The week to 2026-10-29 averaged 0.7 GB and peaked at 4.1 GB.
- **Internal span error anomaly**: excludes web-app, whose browser spans swing with users' networks. Browser errors have their own RUM monitors.
- **Dev and staging monitors notify no one**: `notify()` takes the monitor's environment. They stay visible in Datadog.
- **Docs**: GoAlert's `Macro notify` policy posts once; only pages repeat hourly.

The web app's draft-check fix stays in #9117.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/monitoring/routing.test.ts`

## Prior art

_not recorded_
