---
pr: 11340
title: "fix(search): keep six search processing tasks in production while the email backlog drains"
date: 2026-11-18
area: "search"
crates: []
paths:
  - "infra/stacks/search-processing-service/service.ts"
severity: internal
source: backfilled
---

# fix(search): keep six search processing tasks in production while the email backlog drains

[#11340](https://github.com/macro-inc/macro/pull/11340), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The email topic has six partitions, and at three tasks each production search-processing task consumes two partitions' backlog: the busiest task runs near full CPU while the average stays under the autoscaling target, so autoscaling never adds a task. This raises the production floor to six, one task per partition, while the backlog drains. It was applied to production with a targeted update of the scalable target (minimum 3 to 6), so merging only brings the code in line; the floor goes back down once the backlog is drained.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
