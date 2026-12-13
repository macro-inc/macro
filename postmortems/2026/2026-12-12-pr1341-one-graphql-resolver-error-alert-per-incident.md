---
pr: 1341
title: "fix(monitoring): send one GraphQL resolver error alert per incident and drop the duplicate DB CPU monitor"
date: 2026-12-12
area: "monitoring"
crates:
  - "monitoring"
paths:
  - "infra/stacks/monitoring/monitors/graphql-soup.ts"
  - "infra/stacks/observability/nixos/grafana-provisioning/datadog/graphql-soup.nix"
severity: internal
source: written
---

# fix(monitoring): send one GraphQL resolver error alert per incident and drop the duplicate DB CPU monitor

[#1341](https://github.com/macro-inc/macro-internal/pull/1341).

## Symptom

A macro-db-prod slowdown on 2026-12-12 sent about fifteen "GraphQL soup:
graphql.query.<X> resolver error logs high" alerts within minutes, one per
operation, and small blips set off the per-operation warning on other days.
"GraphQL soup: macro-db-prod CPU high" fired alongside `macrodb-cpu` for the
same CPU.

## Root cause

The resolver error log monitor was grouped by `@graphql.resource` with a
warning at 20 lines. A database failure fails every operation at once, so it
alerted once per operation. The soup DB CPU monitor was added for the rollout
before `macrodb.ts` watched the database's CPU, and it was never removed.

## Fix

The monitor now counts every operation together, critical above 100 lines in
15 minutes with no warning, and its message says how to find the operation and
the cause. The soup DB CPU monitor and its Grafana shadow rules are deleted.

## How it was found

Datadog log counts of "graphql resolver error" in 15-minute windows over five
days, the error logs in the failing traces, and the alert channel's history.

## Prevention

Monitors on a shared dependency's symptoms alert once per incident, not once
per caller.

## Prior art

#14132 and #14133 (2026-12-05) retired other rollout monitors that fired on
ordinary traffic; #1180 applied the stale websocket threshold.
