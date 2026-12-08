---
pr: 5563
title: "fix(gql): notification map"
date: 2026-08-11
area: "gql"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/sidebar/channels-recent-widget.tsx"
  - "apps/web/src/lib/queries/notification/graphql/user-notifications.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(gql): notification map

[#5563](https://github.com/macro-inc/macro/pull/5563), merged 2026-08-11.

## Symptom

The channel sidebar widget treated channels with unread notifications as read.

## Root cause

The local `mapGraphqlNotification` in `queries/notification/graphql/user-notifications.ts` copied metadata without adding its tag.

## Fix

Remove the duplicate mapper and import `mapGraphqlNotification` from `graphql-soup.ts`. Use the shared mapping that supplies the metadata tag expected by unread handling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5538](https://github.com/macro-inc/macro/pull/5538): Earlier fix for unread channels missing from the same sidebar widget.
