---
pr: 5741
title: "fix(notifications): use endpoints to mark entity notifications read and done"
date: 2026-08-19
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/component/Block.tsx"
  - "apps/web/src/features/favorites/sidebar/favorites-section.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-notifications-read-action.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/components/DebouncedNotificationReadMarker.tsx"
  - "apps/web/src/features/notifications/components/MarkMessageNotifications.tsx"
  - "apps/web/src/features/notifications/notification-helpers.ts"
  - "apps/web/src/features/notifications/notification-source.ts"
  - "apps/web/src/lib/queries/notification/entity-mutations.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-notifications.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-update-notifications.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/channel-activity-notifications.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
severity: user-facing
source: enriched
---

# fix(notifications): use endpoints to mark entity notifications read and done

[#5741](https://github.com/macro-inc/macro/pull/5741), merged 2026-08-19.

## Symptom

_not recorded_

## Root cause

The mark-read paths did not consistently update notifications by typed entity references, including pull request blocks and GraphQL list actions.

## Fix

`Block.tsx` supplies a `foreign_entity` reference for pull requests. The entity-list actions and `utils.ts` call `updateNotificationsForEntities` for GraphQL-backed notification changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4867](https://github.com/macro-inc/macro/pull/4867): Fixed stale fetches overwriting a channel mark-read update.
