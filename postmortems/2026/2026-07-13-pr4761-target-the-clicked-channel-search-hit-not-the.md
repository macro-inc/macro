---
pr: 4761
title: "fix(search): target the clicked channel search hit, not the channel's notification"
date: 2026-07-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
severity: user-facing
source: backfilled
---

# fix(search): target the clicked channel search hit, not the channel's notification

[#4761](https://github.com/macro-inc/macro/pull/4761), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A channel search hit in a channel with notifications navigated to the notification's message instead of the clicked hit: the unified list attaches a channel-wide notifications() accessor to every row (search results included), and getChannelEntityTarget let any notification override the hit. Channel-family rows now carry an explicit `target` stamped at construction — the search mapper stamps the matched message — and the resolver activates a stamped target unconditionally, only falling back to the driving notification (inbox behavior, unchanged) for container rows without one.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
