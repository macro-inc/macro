---
pr: 11349
title: "fix(search): keep production email events ten days while the search backlog drains"
date: 2026-11-18
area: "search"
crates: []
paths:
  - "infra/stacks/kafka-cluster/topics.ts"
severity: internal
source: backfilled
---

# fix(search): keep production email events ten days while the search backlog drains

[#11349](https://github.com/macro-inc/macro/pull/11349), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The production search consumer is draining an email backlog whose two furthest-behind partitions were about six and a quarter days deep, close to the topic's seven-day retention, past which unconsumed events are deleted before they are indexed. This keeps the production `macro.email` topic for ten days; every other topic, and every topic outside production, keeps seven. It was applied to production with a targeted update of that one topic (an in-place config change, not a replacement), so merging only brings the code in line; it goes back to seven days once the backlog has drained.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
