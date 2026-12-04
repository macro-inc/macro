---
pr: 7734
title: "fix(calendar): stop calendar reads waiting on local cache startup"
date: 2026-10-07
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/calendars.ts"
  - "apps/web/src/lib/queries/calendar/graphql/flag.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/readiness.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/readiness.test.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calendar): stop calendar reads waiting on local cache startup

[#7734](https://github.com/macro-inc/macro/pull/7734), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Per-host readiness.** A host counts as answering once it has answered any calendar read (`graphql/readiness.ts`).
- **Viewport reads** (`readCalendarRange`): a host that has not answered gets a 1 s head start, well above the 0.34–0.43 s median start. Past it the viewport reads from REST. While that first read is still outstanding, later viewports go straight to REST instead of each waiting their own second. Once the host answers, reads use the cache exactly as before. `readCalendarRange` now returns a `{ kind }` result, so `not-ready` and `unsupported` stay distinct; only `unsupported` marks the host for REST permanently.
- **Refreshes** (`invalidateCalendarOccurrences`): run the change-log delta first only when the controller's host is answering. Otherwise a refresh signal or a mutation's settle would wait minutes on cache startup before the viewports refetch.
- **Mutations:** the RSVP, update, delete and create hooks use the GraphQL path only for an answering host, and REST otherwise. The existing TanStack optimistic patches run either way. Offline writes in that window therefore roll back like REST writes instead of replaying, because the durable queue lives inside the cache that hasn't started.
- **Calendar list** (`useVisibleCalendarsQuery`): it read through urql `cache-first`, which waits behind the same start-up. It feeds the default calendar, the pickers and the event editor. It now gets the same 1 s head start and then lists calendars over REST.
- **Failed or late answers:** a first read that fails, or a late `unsupported` answer, keeps the host unanswered and sends the view to REST. A REST-fallback viewport keeps polling while the server reports `syncing`, as the REST path does.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/readiness.test.ts`

## Prior art

_not recorded_
