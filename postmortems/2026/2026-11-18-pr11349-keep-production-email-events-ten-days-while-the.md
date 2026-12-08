---
pr: 11349
title: "fix(search): keep production email events ten days while the search backlog drains"
date: 2026-11-18
area: "search"
crates: []
paths:
  - "infra/stacks/kafka-cluster/topics.ts"
severity: internal
source: enriched
---

# fix(search): keep production email events ten days while the search backlog drains

[#11349](https://github.com/macro-inc/macro/pull/11349), merged 2026-11-18.

## Symptom

The production search consumer's email backlog approached the topic's retention window, putting unprocessed events at risk of expiry.

## Root cause

The email topic used the shared seven-day retention while the lagging partitions were more than six days behind.

## Fix

Add a ten-day retention override for the production email topic in `infra/stacks/kafka-cluster/topics.ts`. Keep the shared seven-day default for other topics and environments.

## How it was found

The two least-current partitions were roughly six and a quarter days behind.

## Prevention

No new regression test added.

## Prior art

None found.
