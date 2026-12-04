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
source: backfilled
---

# fix(notif): document mention push notificaiton opens message

[#3257](https://github.com/macro-inc/macro/pull/3257), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

a teammate correctly identified that the document_mention notification type attempts to open /md/{channel_uuid} which results in a 401.

The best behaviour for this notification imo is to open the message where the document was mentioned. This PR augments the existing `DocumentMentionMetadata` payload to be composed with the `ChannelMentionMetadata` which sends the required data to the frontend to correctly open the channel message. From there the user can both see the message in context as well as open the document. 

We need to add a migration to delete all the existing `document_mention` notifications because they now become invalid to deserialize. We also add an index on the typename to make this easier in the future

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
