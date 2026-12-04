---
pr: 395
title: "fix(notifications): notifications should focus on click and close"
date: 2025-12-01
area: "notifications"
crates: []
paths:
  - "js/app/packages/notifications/notification-platform.ts"
severity: user-facing
source: enriched
---

# fix(notifications): notifications should focus on click and close

[#395](https://github.com/macro-inc/macro/pull/395), merged 2025-12-01.

## Symptom

Clicking a browser notification could leave the app window unfocused and the notification visible.

## Root cause

The browser notification click callback in `notification-platform.ts` only called `openNotification`.

## Fix

The click callback calls `window.focus()` before opening the notification target. It closes the notification handle after opening the target.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
