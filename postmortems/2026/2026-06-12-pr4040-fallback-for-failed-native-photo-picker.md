---
pr: 4040
title: "fix(ios): fallback for failed native photo picker"
date: 2026-06-12
area: "ios"
crates: []
paths:
  - "js/app/packages/channel/Input/InputActions.tsx"
  - "js/app/packages/channel/Input/create-collapsed-input-state.ts"
  - "js/app/packages/core/mobile/nativePhotoLibrary.ts"
  - "js/app/tauri/photo_library_plugin/ios/Sources/PhotoLibraryPlugin.swift"
severity: user-facing
source: enriched
---

# fix(ios): fallback for failed native photo picker

[#4040](https://github.com/macro-inc/macro/pull/4040), merged 2026-06-12.

## Symptom

A failure to open the native photo picker left no way to attach media through that control.

## Root cause

`AttachNativeMediaAction` in `InputActions.tsx` depended on the native picker without a fallback for a null result.

## Fix

The action clicks a hidden file input when the picker returns null. The input forwards selected files to `commands.attachFiles` and clears its value for reuse.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
