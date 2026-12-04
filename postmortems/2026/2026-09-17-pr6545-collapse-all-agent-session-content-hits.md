---
pr: 6545
title: "fix(search): collapse all agent session content hits"
date: 2026-09-17
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix(search): collapse all agent session content hits

[#6545](https://github.com/macro-inc/macro/pull/6545), merged 2026-09-17.

## Symptom

Collapsed agent session search results still showed one content hit.

## Root cause

In `features/entity/composed/ListEntity.tsx`, `ListEntity` passed a count of one for agent sessions and zero for other entities.

## Fix

Pass `visibleCount={0}` for every entity type. Agent session hits now stay hidden until the result is expanded.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
