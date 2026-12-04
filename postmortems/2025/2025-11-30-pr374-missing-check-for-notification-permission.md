---
pr: 374
title: "fix(notifications): missing check for notification permission explicitly denied"
date: 2025-11-30
area: "notifications"
crates: []
paths:
  - "js/app/packages/notifications/components/BrowserNotificationModal.tsx"
severity: user-facing
source: enriched
---

# fix(notifications): missing check for notification permission explicitly denied

[#374](https://github.com/macro-inc/macro/pull/374), merged 2025-11-30.

## Symptom

The browser notification modal could appear after notifications had already been denied.

## Root cause

The show condition in `useBrowserNotificationModal` had no explicit check for `Notification.permission` being `denied`.

## Fix

`BrowserNotificationModal.tsx` adds `permission !== 'denied'` to the show condition. An explicit browser denial now suppresses the modal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
