---
pr: 3633
title: "fix[mobile]: restructure push notification navigation"
date: 2026-05-28
area: "unknown"
crates: []
paths:
  - "js/app/package.json"
  - "js/app/packages/app/component/PendingNotificationNavigationEffect.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
  - "js/app/packages/notifications/components/NotificationRoute.tsx"
  - "js/app/packages/notifications/index.ts"
  - "js/app/packages/notifications/notification-navigation-intent.ts"
  - "js/app/packages/tauri/src/PushNotification.tsx"
  - "js/app/packages/tauri/src/navigation.ts"
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/src-tauri/Cargo.toml"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix[mobile]: restructure push notification navigation

[#3633](https://github.com/macro-inc/macro/pull/3633), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

`PushNotification.tsx` handled a notification tap by navigating to a temporary notification route that resolved the ID inside a split.

## Fix

The push handler validates the ID and records it in `notification-navigation-intent.ts`. `PendingNotificationNavigationEffect.tsx` waits for a split manager before consuming the ID and opening the notification, and the temporary route is removed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1708](https://github.com/macro-inc/macro/pull/1708): Earlier mobile notification navigation fix.
