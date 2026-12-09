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
source: enriched
---

# fix browser and tauri notifications

[#911](https://github.com/macro-inc/macro/pull/911), merged 2026-01-13.

## Symptom

Browser and native iOS notification clicks did not reliably open and scroll to the targeted channel message or thread.

## Root cause

Notification navigation used the old channel query keys, and the channel message list could handle a missing target before push-opened data finished hydrating.

## Fix

The notification callers now use the channel URL constants. `NotificationRoute.tsx` and `notification-navigation.ts` resolve notification IDs and open their targets, and `MessageList.tsx` briefly retries a missing message lookup during hydration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#527](https://github.com/macro-inc/macro/pull/527): Fixed target-message navigation into a channel from another surface.
