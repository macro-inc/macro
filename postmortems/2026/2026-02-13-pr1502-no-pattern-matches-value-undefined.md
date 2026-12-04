---
pr: 1502
title: "fix(notif): no pattern matches value undefined"
date: 2026-02-13
area: "notif"
crates: []
paths:
  - "js/app/flake.lock"
  - "js/app/packages/app/component/next-soup/filters/filters.ts"
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/core/component/GlobalNotificationBell.tsx"
  - "js/app/packages/core/component/NotificationRenderer.tsx"
  - "js/app/packages/core/component/Notifications.tsx"
  - "js/app/packages/core/component/NotificationsModal.tsx"
  - "js/app/packages/entity/mocks/mockEntityData.ts"
  - "js/app/packages/entity/src/extractors-notification/notification-description-helpers.ts"
  - "js/app/packages/entity/src/extractors-notification/notification-description.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-icon.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-sender-icon.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-sender.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-timestamp.tsx"
  - "js/app/packages/entity/src/types/notification.ts"
  - "js/app/packages/entity/src/utils/filter.ts"
  - "js/app/packages/entity/src/utils/notification.ts"
  - "js/app/packages/entity/tests/notification-description.test.ts"
  - "js/app/packages/entity/tests/notification.test.ts"
  - "js/app/packages/notifications/components/Playground.tsx"
  - "js/app/packages/notifications/notification-helpers.ts"
  - "js/app/packages/notifications/notification-metadata.ts"
  - "js/app/packages/notifications/notification-navigation.ts"
  - "js/app/packages/notifications/notification-platform.ts"
  - "js/app/packages/notifications/notification-stacking.ts"
  - "js/app/packages/notifications/tests/notification-preview.test.ts"
  - "js/app/packages/notifications/tests/notification-stacking.test.ts"
  - "js/app/packages/notifications/types.ts"
  - "js/app/packages/queries/notification/tests/user-notifications.test.tsx"
  - "js/app/packages/queries/notification/user-notifications.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/apiUserNotificationAllOf.ts"
  - "js/app/packages/service-clients/service-notification/openapi.json"
  - "rust/cloud-storage/notification/.sqlx/query-01dd9435cfbfb5050e24e65f854fbe902364f0c8886a49feacd938f7ccf5291c.json"
  - "rust/cloud-storage/notification/.sqlx/query-3b56482fd4025765cb40a4eec09614b1de6f8fec1cfd2a52d4bd1203790a45a0.json"
  - "rust/cloud-storage/notification/.sqlx/query-5ed9ce53ae62e9f7b951d91e63b01a67c76157d88abb22bbfb1f39d92ac5dcc1.json"
  - "rust/cloud-storage/notification/.sqlx/query-73c67fbf678e1479d528adcc5bea7da3261d0a04e24cc16f96ec9f2dea3b2e98.json"
  - "rust/cloud-storage/notification/.sqlx/query-d7db871243688236109f3c665819a0772f2f010406e4f1e17433c310b53c57da.json"
  - "rust/cloud-storage/notification/src/domain/models.rs"
  - "rust/cloud-storage/notification/src/domain/models/queue_message.rs"
  - "rust/cloud-storage/notification_service/src/api/user_notification.rs"
  - "rust/cloud-storage/notification_service/src/api/user_notification/test.rs"
severity: user-facing
source: backfilled
---

# fix(notif): no pattern matches value undefined

[#1502](https://github.com/macro-inc/macro/pull/1502), merged 2026-02-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR creates tests that assert that the serialized version of ApiUserNotification matches the serialized ConnGatewayNotifInner which is the value eventually passed to the client.

then we run codegen and fix the client typescript

- **test for serialization on api user notification**
- **codegen**
- **fix typescript**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/entity/tests/notification-description.test.ts`
- `js/app/packages/entity/tests/notification.test.ts`
- `js/app/packages/notifications/tests/notification-preview.test.ts`
- `js/app/packages/notifications/tests/notification-stacking.test.ts`
- `js/app/packages/queries/notification/tests/user-notifications.test.tsx`

## Prior art

_not recorded_
