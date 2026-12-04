---
pr: 2482
title: "fix: channel message notification read status fixes"
date: 2026-04-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyList.tsx"
  - "js/app/packages/notifications/components/MarkMessageNotifications.tsx"
  - "js/app/packages/notifications/notification-navigation.ts"
  - "js/app/packages/notifications/notification-source.ts"
  - "js/app/packages/notifications/types.ts"
  - "js/app/packages/service-clients/orval.config.ts"
  - "js/app/packages/service-clients/service-notification/generated/client.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValue.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOf.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOfCreatedAt.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOfDeletedAt.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOfSenderId.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOfUpdatedAt.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayInnerNotifValueAllOfViewedAt.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/connGatewayNotificationPayload.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/macroUserIdStr.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notificationTypeName.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/taggedContentValue.ts"
  - "js/app/packages/service-clients/service-notification/generated/zod.ts"
  - "js/app/packages/service-clients/service-notification/openapi.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/macro_user_id/Cargo.toml"
  - "rust/cloud-storage/macro_user_id/src/user_id.rs"
  - "rust/cloud-storage/notification/Cargo.toml"
  - "rust/cloud-storage/notification/src/domain/models.rs"
  - "rust/cloud-storage/notification/src/domain/models/queue_message.rs"
  - "rust/cloud-storage/notification_service/src/api/swagger.rs"
severity: user-facing
source: enriched
---

# fix: channel message notification read status fixes

[#2482](https://github.com/macro-inc/macro/pull/2482), merged 2026-04-09.

## Symptom

Channel message notifications could stay unread after viewing, appear out of order, or open a channel without targeting the unread message.

## Root cause

`MarkMessageNotifications` checked only at mount and could miss a late notification update. New gateway notifications lacked IDs and timestamps, and the channel had no cleanup update for its last-viewed time.

## Fix

Parse gateway notifications into the unified shape and include the notification ID and timestamps. Subscribe to notification updates in `MarkMessageNotifications` and mark the channel viewed on cleanup. Open the latest notification from the sidebar widget so navigation targets its message.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2356](https://github.com/macro-inc/macro/pull/2356): Addressed read marking for notifications opened in the new channel view.
