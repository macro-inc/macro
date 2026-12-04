---
pr: 12807
title: "fix(scheduling): refresh the host's bookings when a guest changes one"
date: 2026-12-02
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/src/features/scheduling/queries/calendar-sync.test.ts"
  - "apps/web/src/features/scheduling/queries/calendar-sync.ts"
  - "apps/web/src/features/scheduling/queries/source.test.ts"
  - "apps/web/src/features/scheduling/queries/source.ts"
  - "apps/web/src/lib/queries/sync/use-query-sync.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(scheduling): refresh the host's bookings when a guest changes one

[#12807](https://github.com/macro-inc/macro/pull/12807), merged 2026-12-02.

## Symptom

An open Scheduling Bookings list did not show guest bookings, moves, or cancellations until reload.

## Root cause

The bookings query did not listen for change signals from the host calendar.

## Fix

`use-query-sync.ts` forwards calendar sync notifications to `features/scheduling/queries/calendar-sync.ts`, which invalidates bookings on sync and reconnect. `source.ts` also refreshes bookings while a change is settling.

## How it was found

Development checks showed guest booking changes delivering calendar sync notifications to the host.

## Prevention

`features/scheduling/queries/calendar-sync.test.ts` and `source.test.ts` cover invalidation and refresh behavior.

## Prior art

None found.
