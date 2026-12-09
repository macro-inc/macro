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
source: enriched
---

# fix(tauri): prevent ios blank screen

[#2240](https://github.com/macro-inc/macro/pull/2240), merged 2026-03-27.

## Symptom

The iOS app could open to a blank screen.

## Root cause

`PlatformNotificationProvider` mounted `BrowserNotificationModal` outside `UserContextProvider` in the Tauri tree. A duplicate provider in `Root.tsx` could shadow the native push provider and initialize a browser path that required Web Locks.

## Fix

`PlatformNotificationProvider.tsx` stops rendering the modal. `Root.tsx` mounts it inside user context and removes the duplicate provider. `TauriProvider.tsx` supplies the default browser provider on the non-Tauri branch.

## How it was found

The PR records the uncaught `UserContext must be used within <UserContextProvider />` startup error.

## Prevention

No new regression test added.

## Prior art

- [#2228](https://github.com/macro-inc/macro/pull/2228): Introduced the notification provider and modal arrangement that caused the regression.
