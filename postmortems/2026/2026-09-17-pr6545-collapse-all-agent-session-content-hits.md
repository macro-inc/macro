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
source: backfilled
---

# fix(search): collapse all agent session content hits

[#6545](https://github.com/macro-inc/macro/pull/6545), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Agent session results in search kept one content hit row visible in collapsed mode. `ListEntity` passed `visibleCount={1}` for `agent_session` while every other entity type passes `0`, so agent rows never fully collapsed. This passes `0` for all types, so collapsed agent results hide every row and the "Show more" toggle still expands them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
