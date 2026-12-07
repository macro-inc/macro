---
pr: 10901
title: "fix(notifications-inbox): select the user id when reading inbox clears"
date: 2026-11-16
area: "notifications-inbox"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/notification-inbox.graphql"
severity: user-facing
source: enriched
---

# fix(notifications-inbox): select the user id when reading inbox clears

[#10901](https://github.com/macro-inc/macro/pull/10901), merged 2026-11-16.

## Symptom

The Inbox could miss an in-progress clear.

## Root cause

`NotificationInboxClears` selected fields under `user` without the ID required by the GraphQL cache, and the source treated a failed read as no clears.

## Fix

`notification-inbox.graphql` selects `user.id` in the operation. Regenerated types carry the cache key field.

## How it was found

The cache reported that `GraphqlUser.id` was missing.

## Prevention

No new regression test added.

## Prior art

None found.
