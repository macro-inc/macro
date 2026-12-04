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
source: enriched
---

# fix(channels): light Chat's dot only for what its sidebar shows

[#12028](https://github.com/macro-inc/macro/pull/12028), merged 2026-11-24.

## Symptom

The Chat navigation dot could remain lit while the sidebar reported no unread conversations.

## Root cause

The dot counted all unread channel inbox rows, including replies, pings, and reactions that the sidebar does not show. The sidebar also treated unseen invites as unread although the inbox did not.

## Fix

Use `unreadChatRows` for the dot so it follows top-level messages and mentions. Remove unseen invite marking from the Chat sidebar.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/components/app/use-navigation-unread.test.tsx` and the mobile and rail sidebar tests for the aligned unread rules.

## Prior art

- [#11647](https://github.com/macro-inc/macro/pull/11647): It added the unseen-invite rule removed here.
