---
pr: 9317
title: "fix(monitoring): include the SQL in the long-running transaction alert"
date: 2026-11-02
area: "monitoring"
crates:
  - "bots"
paths:
  - "docs/runbooks/macrodb.md"
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/monitors/macrodb.ts"
  - "infra/stacks/monitoring/notify.ts"
  - "infra/stacks/monitoring/prod-monitor.ts"
  - "infra/stacks/monitoring/routing.test.ts"
  - "infra/stacks/observability/nixos/goalert/test_macro_alerts_relay.py"
  - "services/bots/goalert-bot/test/format.test.ts"
severity: internal
source: enriched
---

# fix(monitoring): include the SQL in the long-running transaction alert

[#9317](https://github.com/macro-inc/macro/pull/9317), merged 2026-11-02.

## Symptom

A long-running transaction alert gave the host and age without identifying the statement.

## Root cause

The host-level `postgresql.activity.xact_start_age` metric had no SQL statement tag.

## Fix

Use Database Monitoring activity samples grouped by host and normalized SQL in `infra/stacks/monitoring/monitors/macrodb.ts`. Include the statement in notification text and keep the host-age metric for the dashboard graph.

## How it was found

_not recorded_

## Prevention

Update routing and formatting coverage in `infra/stacks/monitoring/routing.test.ts` and `services/bots/goalert-bot/test/format.test.ts`.

## Prior art

None found.
