---
pr: 10791
title: "fix(monitoring): alert on the longest pool wait, graph pools per zone"
date: 2026-11-14
area: "monitoring"
crates: []
paths:
  - "docs/runbooks/macrodb.md"
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/monitors/storage-pool.ts"
  - "infra/stacks/monitoring/routing.test.ts"
severity: internal
source: backfilled
---

# fix(monitoring): alert on the longest pool wait, graph pools per zone

[#10791](https://github.com/macro-inc/macro/pull/10791), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

The cloud-storage-service pool metrics are now on dev, and three things about them differ from what the pool monitor and graphs in #10746 assumed:

- A minute in which every wait sample is zero exports no points, so the metric's average covers only minutes that had a wait and reads as no data when a pool is healthy.
- There is no per-task tag. Tasks in one availability zone share a series, so nothing may be summed across tasks.
- The once-a-minute gauges miss bursts: the reader pool reached 20 of 20 connections for a second while the gauge never showed more than one in use.

## Fix

- **Monitor.** `storage-pool-wait` now takes the longest wait in each minute per pool, counts a minute without one as zero, and averages that over 10 minutes: `avg(last_10m):default_zero(max:db.client.connection.wait_time{...} by {db.client.connection.pool.name}) > 5`, warning at 0.5. A brief wait cannot fire it, a single probe that times out (30 s, so 3 s averaged) raises the warning, and only a pool that stays exhausted reaches the critical. No data stays the healthy state; on dev the query returns the same figures with and without an explicit zero fill, so empty minutes are counted as zero and not interpolated.
- **Graphs.** Every pool graph takes the maximum (or the minimum, for idle connections) by pool and availability zone. Occupancy is the per-second `db.client.connection.used` maximum against `db.client.connection.max`.
- **Test.** The stack test pins the new query and fails if a pool graph sums, averages or takes a percentile of a `db.client.connection.*` metric.
- Header, alert text, runbook and README say the same.

The monitor groups by pool only. With `max` the result is the same however tasks share series, and grouping by zone as well would raise up to three alerts for one exhausted pool; the graphs carry the zone.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/monitoring/routing.test.ts`

## Prior art

_not recorded_
