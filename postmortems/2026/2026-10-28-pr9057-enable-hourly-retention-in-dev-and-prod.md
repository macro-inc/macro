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
source: enriched
---

# fix(notifications): enable hourly retention in dev and prod

[#9057](https://github.com/macro-inc/macro/pull/9057), merged 2026-10-28.

## Symptom

Expired notifications were not automatically removed after the retention worker was introduced.

## Root cause

The stack configs disabled the schedule and enabled dry run.

## Fix

Enable deletion mode in development and production and schedule the worker hourly. Set the alarm to detect three missed invocations using zero for absent samples.

## How it was found

_not recorded_

## Prevention

Added stack configuration and alarm coverage in `infra/stacks/notification-service/retention.test.ts`.

## Prior art

- [#8083](https://github.com/macro-inc/macro/pull/8083): Introduced the disabled, dry-run retention configuration.
