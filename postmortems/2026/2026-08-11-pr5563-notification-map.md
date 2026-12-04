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
source: backfilled
---

# fix(gql): notification map

[#5563](https://github.com/macro-inc/macro/pull/5563), merged 2026-08-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`mapGraphqlNotification()` from `user-notifications.ts` was missing `metadata` `tag` and so the channel widget was seeing all channels as `read`. `graphql-soup.ts` has the correct one and so we use that.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
