---
pr: 11177
title: "fix(calendar): read the sync status on load with the calendar cache"
date: 2026-11-18
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/use-calendar-cache.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): read the sync status on load with the calendar cache

[#11177](https://github.com/macro-inc/macro/pull/11177), merged 2026-11-18.

## Symptom

After reloading a fully cached calendar during first import, the syncing banner could stay hidden even while the server reported syncing.

## Root cause

`use-calendar-cache.ts` learned ingestion status from range fetches and only polled once it already knew about an active sync. A covered range did not fetch.

## Fix

The hook reads sync status on startup and server catch-up using the existing lightweight occurrences request. It polls while the server reports syncing.

## How it was found

A development reproduction showed the banner on a fresh profile, then saw it stay hidden after a cached reload despite the server's status.

## Prevention

`apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts` covers sync status reads on cache startup and recovery.

## Prior art

None found.
