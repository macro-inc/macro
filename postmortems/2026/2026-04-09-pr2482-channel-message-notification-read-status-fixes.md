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
source: backfilled
---

# fix: channel message notification read status fixes

[#2482](https://github.com/macro-inc/macro/pull/2482), merged 2026-04-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

a few issues here:

- backend wasn't returning valid notification types since they didn't have an id field, any mark as seen logic was sending nulls. i fixed this by generating the connection gateway notification type and mapping to the unified notification with a zod-based safe parse
- backend wasn't sending created_at/updated_at on a new notification, this was messing with some of the existing sort logic 
- we didn't have a oncleanup mark channel as viewed, so the last viewed timestamp was out of date
- the markmessagenotifications component had an onmount that read from notifications, however sometimes the notification source wasn't updated so there would be a race condition where we never mark the message as read. now we will subscribe to updates

other changes:
- i clean mark message notifications to assume a single notification for read. this seems to match up with existing logic where we don't send multiple channel message notifications for the same message send. this makes things like unsubscribing after an update easier
- the unread widget indicator now works like a viewed notification stack, so you can keep clicking into it to see new and it will use the target message api. to do this i remove the debounced mark everything for an entity as read on the channel adapter, i don't think we need this anymore

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
