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
source: backfilled
---

# fix(channels): open conversations without loading their read notification history

[#7948](https://github.com/macro-inc/macro/pull/7948), merged 2026-10-13.

## Symptom

Opening a busy channel (e.g. `#macro`, `#bug-reports`) could sit on **"Loading conversation"** for seconds.

When the selected channel isn't in the already-loaded Chat lists (a page load or refresh onto the channel, or a channel past the list's first page), the detail view waits on `useChannelByIdQuery`. Since #6797 that query used the full `Soup` document. Its `notifications` edge has no filter or limit, so the server returns **every notification the viewer ever had in the channel, read ones included**. Opening a channel marks notifications *seen*, not done, so a busy channel keeps one row per message, forever. Two other reads on the same screen did the same: the open channel's unread navigation (`SoupNotifications`) and the rail's lookup for favorites/labels missing from the lists.

## Root cause

_not recorded_

## Fix

- **`ChannelDetailSoup`**, a new document: the channel's preview fields plus `notifications(filter: { states: [UNSEEN] })`.
  - Used by the detail view (`useChannelByIdQuery` on GraphQL), unread navigation (`createChannelNotificationsQuery`) and uncached favorite opens (`fetchChannelSelectionById`).
  - They build identical variables, so an open costs one bounded request.
  - Every consumer only reads unread notifications (mark-read on open, unread thread navigation, latest-target selection), so behaviour is unchanged.
  - The unread-navigation reader is now `filtered: true`, so reading a notification elsewhere refreshes the edge.
  - The document is registered for notification revalidation.
- **Rail by-ID lookup** (`useChannelsByIdsQuery`: favorites, labels, Threads rail) now uses the `channel-list` projection, like every other Chat list.
- The REST fallback is unchanged.

## How it was found

_not recorded_

## Prevention

- New `detail.test.ts` pins the detail document to the unread-only edge.
- `queries.test.ts` covers the GraphQL vs REST routing and the bounded rail lookup.
- `notifications.test.ts` covers refreshing when a known notification is read elsewhere; it fails with `filtered: false`.
- `just check`, `bun run check` and the channel, chat-view, notification and next-soup suites (1,352 tests) pass.
- Exercised in a browser against the local stack, with the before/after timings above.

## Prior art

_not recorded_
