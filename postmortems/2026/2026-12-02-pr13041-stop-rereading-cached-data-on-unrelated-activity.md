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
source: enriched
---

# fix(web): stop rereading cached data on unrelated activity

[#13041](https://github.com/macro-inc/macro/pull/13041), merged 2026-12-02.

## Symptom

An idle tab could reread project identities and unread status in response to unrelated activity, alongside unnecessary polling and reconnect refreshes.

## Root cause

Several readers subscribed to broad activity, focus, or reconnect signals even though their current state was already maintained by more specific updates.

## Fix

Project identity refresh depends on the changed project when the live cache cannot maintain it. Unread status follows notification patches. Activity, access, calls, saved views, and reconnect handling refresh only their affected data.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/activity/queries/realtime.test.ts`, `features/home/queries/use-home-unread-query.test.ts`, and `features/access-requests/queries/live.test.ts` cover the narrowed triggers.

## Prior art

None found.
