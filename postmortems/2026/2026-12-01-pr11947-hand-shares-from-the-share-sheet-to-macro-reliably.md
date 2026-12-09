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
source: enriched
---

# fix(ios): hand shares from the share sheet to Macro reliably

[#11947](https://github.com/macro-inc/macro/pull/11947), merged 2026-12-01.

## Symptom

Sharing a photo or screenshot from iOS could close the system share sheet without opening the app or showing the item.

## Root cause

The share extension completed before learning whether iOS opened the app. Saved items were discoverable only through the share deep link.

## Fix

`NativeShareSheet.tsx` checks for pending shares when the signed-in sheet mounts. `ShareTargetProvider.tsx` and native `share_target/ios.rs` handle staged items even when the link is not delivered.

## How it was found

A report described the share sheet closing with no visible handoff.

## Prevention

`apps/web/src/lib/tauri/ShareTargetProvider.test.tsx` covers pending share pickup.

## Prior art

None found.
