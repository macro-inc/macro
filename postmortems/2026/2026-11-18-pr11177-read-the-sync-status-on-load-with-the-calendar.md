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
source: backfilled
---

# fix(calendar): read the sync status on load with the calendar cache

[#11177](https://github.com/macro-inc/macro/pull/11177), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

On the GraphQL calendar cache path, the `Syncing your calendar…` banner learned the server's sync status only from range fetches. It polled the status only once it already believed the calendar was syncing, and the status starts as ready. After a reload whose visible months were all in the cache, the client fetched nothing, so the banner stayed hidden for the rest of a first import while the server reported syncing.

Reproduced on dev with the server reporting syncing. On a fresh browser profile the banner showed. Once the background backfill had settled, a reload of the same profile fetched no ranges, and the banner was still hidden 75 seconds later, past the one-minute poll.

## Fix

The cache hook now reads the status itself, with the one-row `CalendarOccurrences` page for today that the poll already used. It reads when the cache starts and whenever the cache catches up with the server: on reconnect, coming online, becoming visible, or a cache reset. While the server says syncing, it keeps polling every minute as before. A change still rereads the shown viewports, so the banner appears or leaves without a reload. This matches the REST path, which learns the status from every fetch and refetches on focus.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts`

## Prior art

_not recorded_
