---
pr: 9043
title: "fix(soup-cache): select notification entityType without an alias"
date: 2026-10-28
area: "soup-cache"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/work-feed/tests/wire.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/parking-harness.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-notification-receipt.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
severity: user-facing
source: backfilled
---

# fix(soup-cache): select notification entityType without an alias

[#9043](https://github.com/macro-inc/macro/pull/9043), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

`SoupNotificationStateFields` selected `entityType: targetEntityType`. The
Soup cache adapter stores selected fields under their schema name, then
reads `entityType`, so every cached notification looked incomplete. Any
SoupBackfill page with a notification was rejected and refetched forever
("SoupBackfill page contains an incomplete required cache projection"),
and marking a notification seen or done stopped updating its item.

Fixing the query in the web bundle reaches desktop users right away: the
desktop app runs the adapter from its native binary, which only changes
with a desktop release. The adapter now also reads `targetEntityType` in
a separate change.

## Fix

- Select `entityType` and `targetEntityType` as separate fields.
- Map notifications from `targetEntityType`, which also covers external
  chats.
- Regenerate the GraphQL client and update the notification fixtures.

Watch it: `service:web-app env:prod "incomplete required cache projection"`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/work-feed/tests/wire.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/parking-harness.ts`
- `apps/web/src/lib/queries/channel/unread-cache.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-notification-receipt.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
