---
pr: 1029
title: "fix: mobile app squish"
date: 2026-01-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/app/component/useAppSquishHandlers.ts"
  - "js/app/packages/app/index.html"
  - "js/app/packages/core/mobile/virtualKeyboard.ts"
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/src-tauri/Cargo.toml"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix: mobile app squish

[#1029](https://github.com/macro-inc/macro/pull/1029), merged 2026-01-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Implements two separate solutions for mobile web app and native web app to handle the appearance of the virtual keyboard.

On iOS, we track the visual viewport height, and use those changes to set a CSS variable.

In native web app we use a Tauri plugin to track the appearance and disappearance of the keyboard.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
