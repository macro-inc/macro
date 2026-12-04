---
pr: 12028
title: "fix(channels): light Chat's dot only for what its sidebar shows"
date: 2026-11-24
area: "channels"
crates:
  - "complete_graph"
  - "graphql_notification_inbox"
  - "notification"
  - "notification_inbox"
  - "web"
paths:
  - ".sqlx/query-d1a70a96daf8b66bf5460fa4c3d39741738b36296895e96354764af0d1ac1c8f.json"
  - "apps/web/src/components/app/use-navigation-unread.test.tsx"
  - "apps/web/src/components/app/use-navigation-unread.ts"
  - "apps/web/src/features/channels-view/AGENTS.md"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.test.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-unread.test.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-unread.ts"
  - "apps/web/src/features/notifications-inbox/queries/inbox-unread.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/inbox-unread.ts"
  - "apps/web/src/features/notifications/top-level-channel-notification.test.ts"
  - "apps/web/src/features/notifications/top-level-channel-notification.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.test.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/notification-inbox.graphql"
  - "crates/complete_graph/src/schema/test/notification_inbox.rs"
  - "crates/graphql_notification_inbox/AGENTS.md"
  - "crates/graphql_notification_inbox/src/objects.rs"
  - "crates/notification/AGENTS.md"
  - "crates/notification/src/outbound/entity_notifications.rs"
  - "crates/notification/src/outbound/entity_notifications/test.rs"
  - "crates/notification_inbox/AGENTS.md"
  - "crates/notification_inbox/src/domain/models.rs"
  - "crates/notification_inbox/src/domain/rows.rs"
  - "crates/notification_inbox/src/domain/rows/test.rs"
  - "crates/notification_inbox/src/domain/rows/test/chat.rs"
  - "crates/notification_inbox/src/domain/service.rs"
  - "crates/notification_inbox/src/domain/service/test/unread_rows.rs"
  - "crates/notification_inbox/src/domain/service/unread.rs"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/notifications.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(channels): light Chat's dot only for what its sidebar shows

[#12028](https://github.com/macro-inc/macro/pull/12028), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Chat's dot in the app rail could stay on while the Chat sidebar said "No unread conversations". The dot counted every unread channel row of the notifications inbox, and a row can be unread only because of a thread reply, a reaction or a ping, none of which the sidebar shows. The dot now lights only for what the sidebar can show: top-level messages and mentions, thread mentions included.

#11647 made an unseen invite mark its channel unread in the sidebar so that it would match the dot. The inbox lists an invite but never counts it as unread, so the dot was never lit by one and the sidebar was what disagreed. That part of #11647 is undone.

## Fix

- **Server.** `unread_in_chat` (`crates/notification_inbox`) decides per unread row, from its notifications, because the row kind does not say: a thread row holds replies, mentions and its root message. `notificationInboxUnreadUpdates` gains `chatCount` beside `count`, computed from rows the count already reads, and is also sent when only `chatCount` changed.
- **Where counting stops.** Counting an entity type stops at 100 unread rows. A hundred unread thread replies would now stop it before reaching a message Chat shows, leaving the dot off, so channels go on until 100 of their rows are also unread in Chat, still within the existing 500 groups.
- **Web.** The Chat section sums `chatCount`; every other section still sums `count`.
- **Undo of #11647.** The `topLevelMessagesOnly` filter, `isTopLevelChannelNotification` and `cacheNewChannelUnread` leave invites out again. Its open-time marking stays: opening a channel in Chat still marks its unseen invite seen, which keeps Notifications tidy.
- **Unread only and collapsed sections.** They kept only channels with an unread message, so a channel whose only unread was a thread mention was hidden while the dot was lit. They now keep channels with an unread mention too, on desktop and phone, from the edge the list already loads. The row's unread dot and the section counts are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/use-navigation-unread.test.tsx`
- `apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.test.ts`
- `apps/web/src/features/notifications-inbox/core/inbox-unread.test.ts`
- `apps/web/src/features/notifications-inbox/queries/inbox-unread.test.ts`
- `apps/web/src/features/notifications/top-level-channel-notification.test.ts`
- `apps/web/src/lib/queries/channel/unread-cache.test.ts`

## Prior art

_not recorded_
