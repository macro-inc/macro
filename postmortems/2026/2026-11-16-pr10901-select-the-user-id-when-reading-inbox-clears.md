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
source: backfilled
---

# fix(notifications-inbox): select the user id when reading inbox clears

[#10901](https://github.com/macro-inc/macro/pull/10901), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

The GraphQL cache keys `GraphqlUser` on `id` and rejects a query response
that reaches the user without it (`CacheResponseError: key field
GraphqlUser.id is missing`). `NotificationInboxClears` selected
`user { notificationInboxClears }` without `id`, so every read of inbox
clears failed in the cache. The inbox source catches that failure and
falls back to no clears, so an in-progress clear was silently missed.

## Fix

- Select `id` under `user` in `NotificationInboxClears`
  (`notification-inbox.graphql`) and regenerate `generated/graphql.ts`.
- No other operation reaching `Query.user` omits `id`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
