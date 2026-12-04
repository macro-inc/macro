---
pr: 7189
title: "fix(channel): channel unread notification behavior"
date: 2026-09-29
area: "channel"
crates:
  - "graphql_notification"
  - "notification"
  - "web"
paths:
  - ".sqlx/query-85228310ed99c234c9541676f99c0e94d3fbf11473978471a6c52459f6a8ed28.json"
  - "apps/web/src/components/app/sidebar-next/queries/use-sidebar-unread.test.ts"
  - "apps/web/src/components/app/sidebar-next/queries/use-sidebar-unread.ts"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ChannelUnreadNotifications.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/UnreadNotificationsOverlay.tsx"
  - "apps/web/src/features/channel/Channel/tests/ChannelUnreadNotifications.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/unread-thread-navigation.test.ts"
  - "apps/web/src/features/channel/Channel/unread-thread-navigation.ts"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-replies-fetch-gate.ts"
  - "apps/web/src/features/channel/Thread/create-thread-reply-view.ts"
  - "apps/web/src/features/channel/Thread/tests/create-thread-replies-fetch-gate.test.ts"
  - "apps/web/src/features/channel/Thread/tests/create-thread-reply-view.test.ts"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/ChannelDetailView.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelDetailView.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.test.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.ts"
  - "apps/web/src/features/channels-view/context/channel-detail-source.ts"
  - "apps/web/src/features/channels-view/primitives/create-channel-detail.test.ts"
  - "apps/web/src/features/channels-view/primitives/create-channel-detail.ts"
  - "apps/web/src/features/channels-view/queries.ts"
  - "apps/web/src/features/channels-view/queries/channel-detail-source.test.ts"
  - "apps/web/src/features/channels-view/queries/channel-detail-source.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/components/MarkMessageNotifications.tsx"
  - "apps/web/src/features/notifications/tests/mark-message-notifications.test.tsx"
  - "apps/web/src/features/notifications/top-level-channel-notification.test.ts"
  - "apps/web/src/features/notifications/top-level-channel-notification.ts"
  - "apps/web/src/features/reviews-view/queries/use-reviews-query.test.ts"
  - "apps/web/src/lib/core/util/request-error.test.ts"
  - "apps/web/src/lib/core/util/request-error.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/queries/channel/notification-refresh.test.ts"
  - "apps/web/src/lib/queries/channel/notification-refresh.ts"
  - "apps/web/src/lib/queries/channel/notifications.test.ts"
  - "apps/web/src/lib/queries/channel/notifications.ts"
  - "apps/web/src/lib/queries/channel/register-notification-refresh.test.ts"
  - "apps/web/src/lib/queries/channel/register-notification-refresh.ts"
  - "apps/web/src/lib/queries/channel/selection-by-id.test.ts"
  - "apps/web/src/lib/queries/channel/selection-by-id.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.test.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.ts"
  - "apps/web/src/lib/queries/channel/unread-presence.test.ts"
  - "apps/web/src/lib/queries/channel/unread-presence.ts"
  - "apps/web/src/lib/queries/notification/revalidation.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/channel-list-revalidation.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/items.transport-refetch.test.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-update-notifications.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/channel-list.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/channel-list.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/channel-unread-cache-write.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/channel-unread.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/graphql_notification/src/loaders/test.rs"
  - "crates/graphql_notification/src/query.rs"
  - "crates/notification/src/domain/models/entity_query.rs"
  - "crates/notification/src/outbound/entity_notifications.rs"
  - "crates/notification/src/outbound/entity_notifications/test.rs"
  - "docs/AGENT_GUIDE/channels.md"
  - "rules/ast-grep/ts-feature-components-presentational.yml"
  - "rules/ast-grep/ts-feature-data-no-ui.yml"
  - "rules/ast-grep/ts-feature-layers-use-context.yml"
  - "rules/ast-grep/tsx-feature-components-presentational.yml"
  - "rules/ast-grep/tsx-feature-data-no-ui.yml"
  - "rules/ast-grep/tsx-feature-layers-use-context.yml"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(channel): channel unread notification behavior

[#7189](https://github.com/macro-inc/macro/pull/7189), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel view now shows an unread badge only for unread notifications on top level messages. Opening a channel from channel view always opens the channel to the bottom. Channels now have a "unread notification" chip to take user to unread notifications in threads.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/sidebar-next/queries/use-sidebar-unread.test.ts`
- `apps/web/src/features/channel/Channel/tests/ChannelUnreadNotifications.test.tsx`
- `apps/web/src/features/channel/Channel/tests/unread-thread-navigation.test.ts`
- `apps/web/src/features/channel/Thread/tests/create-thread-replies-fetch-gate.test.ts`
- `apps/web/src/features/channel/Thread/tests/create-thread-reply-view.test.ts`
- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/channels-view/components/ChannelDetailView.test.tsx`
- `apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.test.ts`
- `apps/web/src/features/channels-view/primitives/create-channel-detail.test.ts`
- `apps/web/src/features/channels-view/queries/channel-detail-source.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `apps/web/src/features/home/queries/use-home-query.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/features/notifications/tests/mark-message-notifications.test.tsx`
- `apps/web/src/features/notifications/top-level-channel-notification.test.ts`
- `apps/web/src/features/reviews-view/queries/use-reviews-query.test.ts`
- `apps/web/src/lib/core/util/request-error.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`

## Prior art

_not recorded_
