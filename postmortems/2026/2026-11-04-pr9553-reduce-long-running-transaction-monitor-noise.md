---
pr: 9553
title: "fix(monitoring): reduce long-running transaction monitor noise (alerts 615, 621)"
date: 2026-11-04
area: "monitoring"
crates: []
paths:
  - "docs/runbooks/macrodb.md"
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/monitors/macrodb.ts"
  - "infra/stacks/monitoring/routing.test.ts"
severity: internal
source: enriched
---

# fix(monitoring): reduce long-running transaction monitor noise (alerts 615, 621)

[#9553](https://github.com/macro-inc/macro/pull/9553), merged 2026-11-04.

## Symptom

The long-transaction monitor paged hourly on a single sample that looked 13 to 15 hours old.

## Root cause

The existing monitor treated a transient sample as a sustained issue. The notification listener's delivery transaction could report the time of its original `LISTEN` during the retention sweep.

## Fix

`monitors/macrodb.ts` requires the age to stay high for five minutes. The dashboard plots the same rollup and the runbook explains how to distinguish the listener from a genuine stalled transaction.

## How it was found

Metric timing and transaction-age samples matched listener task start times and the notification retention sweep.

## Prevention

No new regression test added.

## Prior art

- [#9317](https://github.com/macro-inc/macro/pull/9317): changed the same transaction alert to include SQL for diagnosis.
