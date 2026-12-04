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
source: enriched
---

# fix(monitoring): alert on the longest pool wait, graph pools per zone

[#10791](https://github.com/macro-inc/macro/pull/10791), merged 2026-11-14.

## Symptom

The storage pool monitor and graphs could miss brief exhaustion and show no data for healthy minutes.

## Root cause

The monitor averaged samples only when emitted. Its queries also assumed more task-level separation than the metrics provided.

## Fix

`storage-pool.ts` monitors per-pool maximum wait with zero-filled minutes. The dashboard groups pools and avoids summing availability-zone series as if they represented separate tasks.

## How it was found

Development measurements showed full pool occupancy during a burst missed by the sampled gauge.

## Prevention

`infra/stacks/monitoring/routing.test.ts` checks the updated monitor and routing configuration.

## Prior art

None found.
