---
pr: 11717
title: "fix(calendar): keep a just-created event visible while the calendar cache catches up"
date: 2026-11-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/readiness.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/viewport.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/viewport.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep a just-created event visible while the calendar cache catches up

[#11717](https://github.com/macro-inc/macro/pull/11717), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

A just-created Outlook event could vanish from the week grid and Upcoming events for 30 seconds or more, then come back, while its database row stayed intact.

What the dev evidence shows for one occurrence: the tab was mid owner handoff of the local cache (two app builds open), so calendar reads went to REST and showed the new event. About two seconds after the reload, the startup delta sync failed with `cache reads unavailable after owner handoff timeout`, and nothing retried it. Seconds later the cache answered reads again. The next read (the day arrow, or a refetch prompted by any cache change) served the week the cache had covered before the event existed, replacing the REST answer. The event returned only when some later delta ran: the server change log has no entry between the Outlook rewrite and the next edit two minutes later. Pokes that arrive while the cache is not answering skip the delta on purpose, so nothing else brought the cache forward.

The Outlook rewrite (new etag) was incidental. The server side is fine: the GraphQL calendar feed and `calendarChanges` read the primary, and coverage commits never delete.

## Fix

A covered week is only as current as the last delta; a REST answer shows the server as it is. So the cache may answer a viewport only once a delta has read the server after the latest REST answer.

```
before:  REST answer (has event) ─► delta fails ─► cache answers old week ─► event gone
after:   REST answer (has event) ─► delta fails ─► read: cache behind? ─► REST again (event stays)
                                        └─ retry 2s/4s/8s ─► succeeds ─► cache answers (has event)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/viewport.test.ts`
- `apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx`

## Prior art

_not recorded_
