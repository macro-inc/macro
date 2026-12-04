---
pr: 13041
title: "fix(web): stop rereading cached data on unrelated activity"
date: 2026-12-02
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/AppProviders.tsx"
  - "apps/web/src/features/access-requests/queries/live.test.ts"
  - "apps/web/src/features/access-requests/queries/live.ts"
  - "apps/web/src/features/access-requests/queries/source.test.tsx"
  - "apps/web/src/features/access-requests/queries/source.ts"
  - "apps/web/src/features/activity/primitives/my-activity.ts"
  - "apps/web/src/features/activity/queries/feed-query.ts"
  - "apps/web/src/features/activity/queries/overview-query.ts"
  - "apps/web/src/features/activity/queries/realtime.test.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.ts"
  - "apps/web/src/features/notifications-inbox/queries/row-actions.ts"
  - "apps/web/src/features/notifications/tests/notification-updates.test.ts"
  - "apps/web/src/features/notifications/use-notification-updates.ts"
  - "apps/web/src/features/projects/queries/project-identity.test.ts"
  - "apps/web/src/features/projects/queries/project-identity.ts"
  - "apps/web/src/features/projects/queries/project-references.test.ts"
  - "apps/web/src/features/projects/queries/project-references.ts"
  - "apps/web/src/features/projects/queries/project-revalidation.test.ts"
  - "apps/web/src/features/projects/queries/project-revalidation.ts"
  - "apps/web/src/features/projects/queries/project-soup.test.ts"
  - "apps/web/src/features/projects/queries/project-soup.ts"
  - "apps/web/src/features/projects/queries/project-sources.test.ts"
  - "apps/web/src/features/projects/queries/project-sources.ts"
  - "apps/web/src/features/saved-views/AGENTS.md"
  - "apps/web/src/features/saved-views/queries/saved-views.test.ts"
  - "apps/web/src/features/saved-views/queries/saved-views.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/Initiatives.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Initiatives.tsx"
  - "apps/web/src/lib/core/component/TopBar/shareModal.test.tsx"
  - "apps/web/src/lib/queries/access-requests/requests.test.ts"
  - "apps/web/src/lib/queries/access-requests/requests.ts"
  - "apps/web/src/lib/queries/activity/push-registry.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/use-calendar-cache.ts"
  - "apps/web/src/lib/queries/calendar/tests/replaced-host.test.tsx"
  - "apps/web/src/lib/queries/call/call.test.tsx"
  - "apps/web/src/lib/queries/call/call.ts"
  - "apps/web/src/lib/queries/chat.test.ts"
  - "apps/web/src/lib/queries/chat.ts"
  - "apps/web/src/lib/queries/harnesses/harnesses.ts"
  - "apps/web/src/lib/queries/harnesses/request-access.test.ts"
  - "apps/web/src/lib/queries/invalidate-on-reconnect.test.ts"
  - "apps/web/src/lib/queries/invalidate-on-reconnect.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/call-list-revalidation.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/call-list-revalidation.ts"
  - "apps/web/src/lib/queries/soup/graphql/initiative-list-revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-activity-updates.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-activity-updates.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(web): stop rereading cached data on unrelated activity

[#13041](https://github.com/macro-inc/macro/pull/13041), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

An idle tab re-read data it already had. Every activity push (a message in any channel the viewer is in, any edit to a shared item) made every project chip read `InitiativeIdentity` again and made the sidebar's unread dot read `HomeUnreadPresence` again, on every route. Several queries also polled (active calls every 30 s, access-request state every 30 s and on every focus), saved views read again twice per tab switch, the calendar resynced on every show, and a gateway reconnect invalidated every TanStack query. The normalized GraphQL cache and the existing pushes already keep most of this current.

## Fix

Each reader now reads again only for the change it cannot get another way:

```
activity push (entities, events)
  ├─ project identity chip ── only without a live cache, and only if it names the project
  ├─ project detail / references ── only if it names the project (or a listed database/pipeline)
  ├─ ProjectSoup ── only if it names a loaded project; every push without a live cache
  ├─ unread presence ── never (notification patches drive it)
  └─ activity feed ── shows the viewer's own pushed events on top; reads again only when it must

Soup patch batch
  └─ initiative readers ── project created/changed/deleted, a task in a loaded project,
                           or a patch for a project a chip shows as missing

gateway reconnect
  ├─ native mobile ── cancels reads in flight, invalidates only gateway-fed roots
  └─ web/desktop ── reads active calls again; calendar resyncs
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/access-requests/queries/live.test.ts`
- `apps/web/src/features/access-requests/queries/source.test.tsx`
- `apps/web/src/features/activity/queries/realtime.test.ts`
- `apps/web/src/features/home/queries/use-home-unread-query.test.ts`
- `apps/web/src/features/notifications/tests/notification-updates.test.ts`
- `apps/web/src/features/projects/queries/project-identity.test.ts`
- `apps/web/src/features/projects/queries/project-references.test.ts`
- `apps/web/src/features/projects/queries/project-revalidation.test.ts`
- `apps/web/src/features/projects/queries/project-soup.test.ts`
- `apps/web/src/features/projects/queries/project-sources.test.ts`
- `apps/web/src/features/saved-views/queries/saved-views.test.ts`
- `apps/web/src/lib/core/component/AI/component/tool/Initiatives.test.tsx`
- `apps/web/src/lib/core/component/TopBar/shareModal.test.tsx`
- `apps/web/src/lib/queries/access-requests/requests.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts`
- `apps/web/src/lib/queries/calendar/tests/replaced-host.test.tsx`
- `apps/web/src/lib/queries/call/call.test.tsx`
- `apps/web/src/lib/queries/chat.test.ts`
- `apps/web/src/lib/queries/harnesses/request-access.test.ts`
- `apps/web/src/lib/queries/invalidate-on-reconnect.test.ts`

## Prior art

_not recorded_
