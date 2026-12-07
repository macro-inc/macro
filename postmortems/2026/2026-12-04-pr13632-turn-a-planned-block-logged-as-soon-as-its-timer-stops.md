---
pr: 13632
title: "fix(calendar): turn a planned block logged as soon as its timer stops"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/primitives/running-timer.ts"
  - "apps/web/src/features/time-tracking/queries/planned-sessions.ts"
  - "apps/web/src/features/time-tracking/queries/timer.test.ts"
  - "apps/web/src/features/time-tracking/queries/timer.ts"
  - "apps/web/src/features/time-tracking/running-timer-root.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/planned-sessions.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/time-tracking.graphql"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-04-pr13632-turn-a-planned-block-logged-as-soon-as-its-timer-stops.md"
severity: user-facing
source: written
---

# fix(calendar): turn a planned block logged as soon as its timer stops

[#13632](https://github.com/macro-inc/macro/pull/13632), merged 2026-12-04.

## Symptom

After Stop on a timer started from a planned calendar block, the block stayed planned for about two seconds on dev before turning logged. A Start pressed on it in that time met the server's "planned session not found".

## Root cause

`stopTimer` is a plain mutation, never queued, because the server's clock decides the stop. The normalized cache writes a plain mutation's records but never edits a cached list. The reply named the planned session its entry replaced only by id, and the client did not select it. So nothing took the session off the cached planned windows or put the entry on the logged one until the `time_tracking_changed` push read them again.

## Fix

Stop and a switching start select the replaced session. `cacheStoppedTimer` then reads each affected list through an identity-only cache-write document, drops the session or adds the entry, and writes the list back with the reply's cache session generation. Optimistic link recipes are fixed when a write is queued, so they cannot carry an id the server names only in its reply. A server from before planned sessions refuses a document selecting the new field, so the write is sent again without it.

## How it was found

The dev walk of planned blocks (#13518) timed Stop: the push arrived at +0.4 s and the block turned logged at about +2 s.

## Prevention

`timer.test.ts` drives `stopTimer` and `startTimer` against a fake cache and asserts which lists they write, including against a server that refuses the field. An embedded object is replaced whole on write, so a cache-write document must select the list's scalars (`complete`, `nextCursor`) beside the identities, or the full read misses.

## Prior art

- [#12028](https://github.com/macro-inc/macro/pull/12028) introduced the `...Without<field>` fallback document for a server that refuses a newly selected field; this fix reuses its shape.
- [#13290](https://github.com/macro-inc/macro/pull/13290): a re-read that lags a local write can put stale state back. Here the push re-reads time tracking from the primary, and reads in flight before the stop are refreshed by the cache's mutation fence.
- [#13306](https://github.com/macro-inc/macro/pull/13306): reading the cache late to predict a write raced with cache writes. Here the reads run after the reply is written, not under a deadline.
- No earlier fix of a plain mutation's reply that left cached lists stale was found.
