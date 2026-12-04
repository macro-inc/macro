---
pr: 8711
title: "fix(cache): keep mounted live data when a refetch fails"
date: 2026-10-24
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
severity: user-facing
source: backfilled
---

# fix(cache): keep mounted live data when a refetch fails

[#8711](https://github.com/macro-inc/macro/pull/8711), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

A failed notification refresh crashed the whole app into the fatal error screen with `Cannot read properties of undefined (reading 'items')`. On dev it hit twice in one session (21:03:02 in the phone Add guests sheet, 21:07:00 on desktop) and once in a second session (21:04:23), each beside `Failed to reconcile notification state … pool timed out while waiting for an open connection` while dev's storage service was out of database connections. The session replay console logs show the same stack in production:

| Day | Entries | Sessions |
| --- | --- | --- |
| October 12 | 12 | 3 |
| October 13 | 37 | 10 |
| October 19 | 8 | 4 |

The crash didn't reach Datadog. Its browser error tracking only receives the legacy desktop app.

## Fix

After a notification write, `revalidateNotificationReaders` re-runs every mounted Soup page's operation network-only. urql delivers that result to the mounted page too, and `normalizedCacheExchange` reconciled every result for an active operation into its live view, errors included. The server answered with a GraphQL error and partial data (`user.soup: null`). The reconcile (`merge: false`) removed `soup` from the page objects the list already held. `createSoupLiveQuery`'s `records`/`baseline` accessors had filtered those pages at selection time, then read `.items` of the cleared field from a reactive effect, outside the selection's error handling, and the error reached the root boundary.

```
mounted Soup page ─┐
                   ├─ same operation key ─► exchange live view ◄─ refresh result {soup: null, errors}
refresh (network-only)                           before: reconcile in place → soup gone → crash
                                                 after:  keep the view, deliver the error
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`

## Prior art

_not recorded_
