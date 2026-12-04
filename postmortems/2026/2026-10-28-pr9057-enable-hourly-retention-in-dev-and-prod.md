---
pr: 9057
title: "fix(notifications): enable hourly retention in dev and prod"
date: 2026-10-28
area: "notifications"
crates:
  - "notification_retention_handler"
paths:
  - "docs/runbooks/notification-retention.md"
  - "infra/bun.lock"
  - "infra/stacks/notification-service/AGENTS.md"
  - "infra/stacks/notification-service/Pulumi.dev.yaml"
  - "infra/stacks/notification-service/Pulumi.prod.yaml"
  - "infra/stacks/notification-service/package.json"
  - "infra/stacks/notification-service/retention.test.ts"
  - "infra/stacks/notification-service/retention.ts"
  - "services/notification_retention_handler/AGENTS.md"
severity: internal
source: backfilled
---

# fix(notifications): enable hourly retention in dev and prod

[#9057](https://github.com/macro-inc/macro/pull/9057), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Notification retention was introduced in #8083 with both schedules disabled
and dry-run enabled, so deploying it did not automatically remove expired
history. Enable bounded cleanup while keeping its maintenance cadence hourly.

## Fix

- Enable deletion mode in both dev and prod stack configurations.
- Run the existing 30-day retention worker hourly instead of every five
  minutes, retaining its batching, timeout, and concurrency limits.
- Detect three consecutive missed hourly invocations, filling absent
  metric samples with zero so older invocations cannot mask a stopped schedule.
- Exercise both checked-in stack configurations in resource-graph tests,
  covering the hourly schedule, deletion payload, and inactivity alarm.
  Use a YAML parser compatible with the declared Bun toolchain.
- Update the runbook and owning directory guides with activation behavior,
  rollout prerequisites, and the maximum scheduled capacity of 240,000
  parent deletions per day.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/notification-service/retention.test.ts`

## Prior art

_not recorded_
