---
pr: 911
title: "fix browser and tauri notifications"
date: 2026-01-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/dock/QuickAccess.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/notifications/components/NotificationRoute.tsx"
  - "js/app/packages/notifications/notification-navigation.ts"
  - "js/app/packages/queries/notification/user-notifications.ts"
  - "js/app/packages/service-clients/service-notification/client.ts"
  - "js/app/packages/tauri/src/PushNotification.tsx"
  - "js/app/packages/tauri/src/navigation.ts"
severity: user-facing
source: backfilled
---

# fix browser and tauri notifications

[#911](https://github.com/macro-inc/macro/pull/911), merged 2026-01-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixed notification navigation for browser and native ios notifications so channel message + thread targets reliably open/scroll

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
