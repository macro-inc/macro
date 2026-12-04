---
pr: 9159
title: "fix(notifications): stop calling the Android permission prompt a browser one"
date: 2026-10-30
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(notifications): stop calling the Android permission prompt a browser one

[#9159](https://github.com/macro-inc/macro/pull/9159), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Found during Android offline and OTA qualification (MACRO-4347). The Android app's notification permission prompt said "Enable Browser Notifications", although its Enable action already requests the Android notification permission through the native notification provider.

## Fix

- Android now says **Enable Notifications**. Desktop keeps **Enable Desktop Notifications** and web keeps **Enable Browser Notifications**.
- Updates the web agent guide and the Settings walkthrough that describe the prompt's wording.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
