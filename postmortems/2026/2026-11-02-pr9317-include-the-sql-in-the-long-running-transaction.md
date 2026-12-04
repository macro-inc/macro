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
source: backfilled
---

# fix(monitoring): include the SQL in the long-running transaction alert

[#9317](https://github.com/macro-inc/macro/pull/9317), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

The long-running transaction notification named only the host and age, so
the next step was always opening Database Monitoring to see which
statement was holding the transaction.

MACRO-4522

## Fix

`postgresql.activity.xact_start_age` is a host-level max and has no SQL
tag, so a metric monitor cannot interpolate the statement. This monitor
now reads Database Monitoring activity samples grouped by host and
`@db.statement`. The notification includes the normalized SQL.

The dashboard graph still plots `xact_start_age` with the same 1800s /
600s markers.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/monitoring/routing.test.ts`
- `infra/stacks/observability/nixos/goalert/test_macro_alerts_relay.py`
- `services/bots/goalert-bot/test/format.test.ts`

## Prior art

_not recorded_
