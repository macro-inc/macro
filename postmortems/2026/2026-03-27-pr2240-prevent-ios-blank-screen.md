---
pr: 2240
title: "fix(tauri): prevent ios blank screen"
date: 2026-03-27
area: "tauri"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/notifications/components/PlatformNotificationProvider.tsx"
  - "js/app/packages/tauri/src/TauriProvider.tsx"
severity: user-facing
source: backfilled
---

# fix(tauri): prevent ios blank screen

[#2240](https://github.com/macro-inc/macro/pull/2240), merged 2026-03-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes issue introduced in https://github.com/macro-inc/macro/pull/2228

  1. BrowserNotificationModal was embedded inside PlatformNotificationProvider. On
  Tauri/iOS, MaybePushNotificationRegistration renders PlatformNotificationProvider
  outside UserContextProvider (it wraps the entire app tree). When that provider
  rendered BrowserNotificationModal, the modal called useIsAuthenticated()
  unconditionally — which throws "UserContext must be used within <UserContextProvider
  />" since UserContextProvider hadn't been entered yet. This uncaught error caused the
   blank screen.
  2. A second PlatformNotificationProvider (no overrideDefault) was added in Root.tsx.
  On iOS, createDefaultBrowserInterface checks Notification in window — if it's present
   (iOS 16.4+), it calls createTabLeaderSignal → new Tab() →
  navigator.locks.request(...), which may not exist on older iOS WKWebView. This also
  silently shadowed the correct Tauri push notification provider.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
