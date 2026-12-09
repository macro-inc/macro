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
source: enriched
---

# fix(search): keep production email events seven days again

[#11746](https://github.com/macro-inc/macro/pull/11746), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

Production retained a temporary ten-day email topic override introduced during the search backlog.

## Fix

`infra/stacks/kafka-cluster/topics.ts` removes the override after the backlog cleared. The search freshness runbook records seven-day retention for every topic.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#11349](https://github.com/macro-inc/macro/pull/11349): added the temporary ten-day retention during backlog recovery.
