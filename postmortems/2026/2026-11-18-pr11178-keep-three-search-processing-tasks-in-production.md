---
pr: 11178
title: "fix(search): keep three search processing tasks in production"
date: 2026-11-18
area: "search"
crates: []
paths:
  - "infra/stacks/search-processing-service/service.ts"
severity: internal
source: enriched
---

# fix(search): keep three search processing tasks in production

[#11178](https://github.com/macro-inc/macro/pull/11178), merged 2026-11-18.

## Symptom

Production search processing fell days behind on indexing email, with unprocessed events approaching Kafka retention.

## Root cause

`search-processing-service/service.ts` used a one-task minimum and deploy desired count. Autoscaling followed CPU rather than consumer lag.

## Fix

`service.ts` introduces `MIN_TASKS` and uses it for desired capacity and autoscaling. Production keeps at least three tasks while the backlog drains.

## How it was found

Consumer lag showed old unprocessed email events near the retention window, and the partitions started catching up at three tasks.

## Prevention

No new regression test added.

## Prior art

None found.
