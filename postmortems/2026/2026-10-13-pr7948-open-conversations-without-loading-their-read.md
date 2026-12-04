---
pr: 7948
title: "fix(channels): open conversations without loading their read notification history"
date: 2026-10-13
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/queries.test.ts"
  - "apps/web/src/features/channels-view/queries.ts"
  - "apps/web/src/features/channels-view/queries/channel-search-source.test.ts"
  - "apps/web/src/lib/queries/channel/detail.test.ts"
  - "apps/web/src/lib/queries/channel/detail.ts"
  - "apps/web/src/lib/queries/channel/notifications.test.ts"
  - "apps/web/src/lib/queries/channel/notifications.ts"
  - "apps/web/src/lib/queries/channel/selection-by-id.ts"
  - "apps/web/src/lib/queries/notification/revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/channel-detail.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
severity: user-facing
source: enriched
---

# fix(channels): open conversations without loading their read notification history

[#7948](https://github.com/macro-inc/macro/pull/7948), merged 2026-10-13.

## Symptom

Opening a busy channel outside the loaded list could show Loading conversation for several seconds.

## Root cause

`useChannelByIdQuery` used the full Soup document with an unbounded notifications edge, so it loaded the channel's entire seen history.

## Fix

`channel/detail.ts` uses `ChannelDetailSoup` with an unseen-only filter. Channel detail, unread navigation, and uncached favorite opening share the same request variables.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/channel/detail.test.ts` and `notifications.test.ts` cover the bounded detail and unread queries.

## Prior art

- [#6797](https://github.com/macro-inc/macro/pull/6797): Switched channel details to the full Soup document.
