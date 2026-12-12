---
pr: 1180
title: "fix(monitoring): apply the stale websocket surge threshold"
date: 2026-12-12
area: "monitoring"
crates:
  - "monitoring"
paths:
  - "infra/stacks/monitoring/monitors/graphql-soup.ts"
severity: internal
source: written
---

# fix(monitoring): apply the stale websocket surge threshold

[#1180](https://github.com/macro-inc/macro-internal/pull/1180).

## Symptom

The "GraphQL soup: websocket upgrade surge" monitor fired 21 times in 12 hours
on ordinary traffic.

## Root cause

The live Datadog monitor still had the rollout thresholds (300/150). Main has
had 1800/1200 since 2026-11-05, but the monitoring stack was last applied on
2026-10-29: later applies failed with 403s and nothing re-ran it.

## Fix

Refreshes the monitor's notes so merging runs Deploy Monitoring, which applies
main's monitors, including the raised thresholds.

## How it was found

The alert's query in Datadog against the code on main, then the Pulumi stack's
update history.

## Prevention

Deploy Monitoring runs on every change to the stack, so main and Datadog no
longer drift silently; a failed apply fails that workflow visibly.

## Prior art

None found.
