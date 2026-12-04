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
source: enriched
---

# fix(soup-cache): select notification entityType without an alias

[#9043](https://github.com/macro-inc/macro/pull/9043), merged 2026-10-28.

## Symptom

Soup backfill could repeatedly fetch pages containing notifications, and marking a
notification seen or done could fail to update the corresponding item.

## Root cause

`SoupNotificationStateFields` aliased `targetEntityType` as `entityType`. The cache
adapter stores fields by schema name, so the required `entityType` remained absent.

## Fix

`apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql` selects both
fields independently. `graphql-soup.ts` maps the app notification from
`targetEntityType` while the cache receives its required schema field.

## How it was found

Backfill logged an incomplete required cache projection for pages with notifications.

## Prevention

`apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`,
`graphql-notification-receipt.test.ts`, and `graphql-channel-list-updates.test.ts`
update notification fixtures to exercise both type fields.

## Prior art

None found.
