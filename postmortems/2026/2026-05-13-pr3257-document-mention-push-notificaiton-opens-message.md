---
pr: 3257
title: "fix(notif): document mention push notificaiton opens message"
date: 2026-05-13
area: "notif"
crates: []
paths:
  - "js/app/packages/entity/mocks/mockEntityData.ts"
  - "js/app/packages/notifications/notification-navigation.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/documentMentionMetadata.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/documentMentionMetadataAllOf.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/documentMentionMetadataAllOfFileType.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/documentMentionMetadataAllOfSubType.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/documentMentionMetadataSenderProfilePictureUrl.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-notification/generated/zod.ts"
  - "js/app/packages/service-clients/service-notification/openapi.json"
  - "js/bun.lock"
  - "rust/cloud-storage/comms_service/src/notification.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260513193557_delete_outdated_notifs.sql"
  - "rust/cloud-storage/model_notifications/src/metadata.rs"
  - "rust/cloud-storage/notification_service/src/api/user_notification/test.rs"
severity: user-facing
source: enriched
---

# fix(notif): document mention push notificaiton opens message

[#3257](https://github.com/macro-inc/macro/pull/3257), merged 2026-05-13.

## Symptom

Opening a document-mention push notification tried to load a channel ID as a markdown document and returned 401.

## Root cause

The `document_mention` handler in `notification-navigation.ts` used document navigation with `notification.entity_id`, which referred to the source channel. The payload lacked the message coordinates.

## Fix

Include channel mention metadata in `DocumentMentionMetadata` and send the source message and optional thread IDs. Route the notification to the channel message. The `20260513193557_delete_outdated_notifs.sql` migration removes old payloads and adds a notification type index.

## How it was found

A teammate reproduced the 401 by opening the push notification.

## Prevention

Update the document mention fixture in `mockEntityData.ts` and the notification model tests for the new metadata.

## Prior art

None found.
