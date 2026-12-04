---
pr: 2228
title: "fix(platform): move out notification provider, to disable modal when not authed"
date: 2026-03-26
area: "platform"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/notifications/components/BrowserNotificationModal.tsx"
  - "js/app/packages/notifications/components/PlatformNotificationProvider.tsx"
  - "js/app/packages/tauri/src/TauriProvider.tsx"
severity: user-facing
source: backfilled
---

# fix(platform): move out notification provider, to disable modal when not authed

[#2228](https://github.com/macro-inc/macro/pull/2228), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **fix(platform): move out notification provider to have access to user authentication check**
- **remove**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
