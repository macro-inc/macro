---
pr: 11746
title: "fix(search): keep production email events seven days again"
date: 2026-11-21
area: "search"
crates: []
paths:
  - "docs/runbooks/search-freshness.md"
  - "infra/stacks/kafka-cluster/topics.ts"
  - "infra/stacks/monitoring/monitors/search-freshness.ts"
severity: internal
source: backfilled
---

# fix(search): keep production email events seven days again

[#11746](https://github.com/macro-inc/macro/pull/11746), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Production kept `macro.email` events ten days while the search consumer drained a backlog more than six days deep. The backlog has been clear since 20 Nov, so this drops the override and every topic keeps seven days again.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
