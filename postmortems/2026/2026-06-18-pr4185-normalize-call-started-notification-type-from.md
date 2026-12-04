---
pr: 4185
title: "fix(notifications): normalize call_started notification type from kebab-case to snake_case"
date: 2026-06-18
area: "notifications"
crates: []
paths:
  - "js/app/packages/core/types/index.ts"
  - "js/app/packages/entity/src/extractors-notification/notification-description-helpers.ts"
  - "js/app/packages/entity/src/extractors-notification/notification-icon.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-row.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
  - "js/app/packages/entity/src/utils/notification.ts"
  - "js/app/packages/notifications/notification-metadata.ts"
  - "js/app/packages/notifications/notification-navigation.ts"
  - "js/app/packages/notifications/notification-preview.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/callStartedMetadata.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/callStartedMetadataChannelName.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/callStartedMetadataSenderProfilePictureUrl.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEvent.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfOnenine.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfOnenineTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfOneseven.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfOnesevenTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreefive.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreefiveTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreenine.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreenineTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreeone.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreeoneTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreeseven.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreesevenTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreethree.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfThreethreeTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwofive.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwofiveTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwonine.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwonineTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwoone.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwooneTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwoseven.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwosevenTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwothree.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/notifEventOneOfTwothreeTag.ts"
  - "js/app/packages/service-clients/service-notification/generated/zod.ts"
  - "js/app/packages/service-clients/service-notification/openapi.json"
  - "rust/cloud-storage/call/src/domain/service.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260618152324_rename_call_started_notification_type.sql"
  - "rust/cloud-storage/model_notifications/src/lib.rs"
  - "rust/cloud-storage/model_notifications/src/metadata.rs"
  - "rust/cloud-storage/model_notifications/src/metadata/test.rs"
severity: user-facing
source: backfilled
---

# fix(notifications): normalize call_started notification type from kebab-case to snake_case

[#4185](https://github.com/macro-inc/macro/pull/4185), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Normalize the `call-started` notification type to `call_started` (snake_case) to match the naming convention used by all other notification types and the `define_notif_event!` macro invariant.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
