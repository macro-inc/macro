---
pr: 11947
title: "fix(ios): hand shares from the share sheet to Macro reliably"
date: 2026-12-01
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/features/sharing/native-share-sheet/NativeShareSheet.tsx"
  - "apps/web/src/lib/tauri/ShareTargetProvider.test.tsx"
  - "apps/web/src/lib/tauri/ShareTargetProvider.tsx"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/gen/apple/NotificationServiceExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/ShareExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/ShareExtension/ShareViewController.swift"
  - "apps/web/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/project.yml"
  - "apps/web/tauri/src-tauri/src/share_target/ios.rs"
  - "apps/web/tauri/src-tauri/src/share_target/shared.rs"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
  - "apps/web/tests/native/ios/README.md"
severity: user-facing
source: backfilled
---

# fix(ios): hand shares from the share sheet to Macro reliably

[#11947](https://github.com/macro-inc/macro/pull/11947), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Sharing a screenshot or photo to Macro from the iOS share sheet could end with nothing happening: the share sheet closed, Macro never opened, and the item was never seen again (task: https://macro.com/app/task/01a2093f-3fba-7cb5-bb43-a4617b4ddc5d).

The handoff works on the iOS 26.2 and 27.2 simulators, but three things in it can make it fail silently on a device:

- iOS has no supported API for a share extension to open its app. The extension called `UIApplication.open` (reached through the responder chain) without a completion handler and finished the extension request in the same breath, before iOS had acted on the open. When iOS refuses or drops that open, the extension's near-transparent view just goes away.
- The files the extension saved could only be found through the `macro://share` link. If the link never arrived, they sat in the App Group container forever, and opening Macro by hand showed nothing.
- The extension logged nothing, so a device log could not show which step stopped.

## Fix

```
Share sheet ─▶ ShareExtension ─ writes incoming/share_<UUID>.<ext>, stamps it, moves it to share_<UUID>.<ext>
                   │
                   ├─ open macro://share?files=… ──▶ wait for iOS's answer (≤ 5 s)
                   │        opened (or host went to background / Macro took the files) ─▶ finish
                   │        refused / no answer ─▶ "Saved. Open Macro to finish sharing." [Done]
                   ▼
Macro: get_pending_share_filenames = the link's files, or else share_* files from the last 24 h
       link event ─▶ load that link's files, replacing the open share
       share sheet mount / return to foreground (signed in) ─▶ load only if no share is open
       one load at a time; pop_shared_files takes files out of the pending set ─▶ Share to Macro sheet
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/tauri/ShareTargetProvider.test.tsx`
- `apps/web/tests/native/ios/README.md`

## Prior art

_not recorded_
