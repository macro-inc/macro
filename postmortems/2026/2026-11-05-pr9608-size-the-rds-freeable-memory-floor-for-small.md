---
pr: 9608
title: "fix(monitoring): size the RDS freeable memory floor for small instances"
date: 2026-11-05
area: "monitoring"
crates: []
paths:
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/monitors/rds.ts"
severity: internal
source: enriched
---

# fix(monitoring): size the RDS freeable memory floor for small instances

[#9608](https://github.com/macro-inc/macro/pull/9608), merged 2026-11-05.

## Symptom

The RDS freeable-memory monitor stayed in alert for a healthy small instance.

## Root cause

The monitor used a fixed 2 GB threshold even for an instance with 2 GiB of total RAM.

## Fix

`infra/stacks/monitoring/monitors/rds.ts` updates the query and thresholds to account for smaller instances. The alert text explains the metric and the monitoring docs record the change.

## How it was found

Two weeks of freeable memory and swap metrics showed the small instance operating around 1.1 GB free without swapping.

## Prevention

No new regression test added.

## Prior art

None found.
