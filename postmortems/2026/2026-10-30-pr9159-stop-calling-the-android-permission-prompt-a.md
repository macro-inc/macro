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
source: enriched
---

# fix(notifications): stop calling the Android permission prompt a browser one

[#9159](https://github.com/macro-inc/macro/pull/9159), merged 2026-10-30.

## Symptom

The Android notification permission prompt called itself a browser prompt.

## Root cause

The prompt wording did not distinguish Android from web, although the action used the native notification provider.

## Fix

Use “Enable Notifications” in the Android notification prompt. Update the web and Settings guidance to match.

## How it was found

Android offline and OTA qualification surfaced the wording.

## Prevention

No new regression test added.

## Prior art

- [#8368](https://github.com/macro-inc/macro/pull/8368): previously corrected the native desktop prompt wording.
