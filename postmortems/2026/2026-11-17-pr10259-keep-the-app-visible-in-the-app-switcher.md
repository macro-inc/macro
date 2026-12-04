---
pr: 10259
title: "fix(ios): keep the app visible in the app switcher"
date: 2026-11-17
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/src/lib/tauri/push-api.ts"
  - "apps/web/tauri/ios_push_plugin/AGENTS.md"
  - "apps/web/tauri/ios_push_plugin/ios/Sources/NotificationsPlugin.swift"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(ios): keep the app visible in the app switcher

[#10259](https://github.com/macro-inc/macro/pull/10259), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

On iOS the app went completely blank whenever it stopped being active: in the app switcher, as soon as the swipe-up gesture began, and under Control Center, Notification Center and system alerts. The push plugin covered the WebView on every `willResignActive`, so that a later resume from a notification tap would not show the previous page. A tap on a banner over the running app also blanked it before navigating.

## Fix

The cover now exists only while a tap is pending, and only when the person is not looking at the app.

```text
tap arrives ──► app on screen? ──yes──► navigate in place, no cover
                     │ no (background, Lock Screen, Notification Center, cold launch)
                     ▼
        covered until the destination draws,
        auth/retry UI releases it, or the deadline passes

app leaves the foreground with no tap ──► never covered
```

iOS opens the app from a notification on its launch screen, not on its last snapshot. The cover is the same blank surface, so a tap that opens the app goes from launch screen to destination with nothing in between. Covering on every exit from the foreground was never needed for that.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
