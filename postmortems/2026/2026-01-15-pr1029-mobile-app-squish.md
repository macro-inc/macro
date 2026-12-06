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
source: enriched
---

# fix: mobile app squish

[#1029](https://github.com/macro-inc/macro/pull/1029), merged 2026-01-15.

## Symptom

The mobile app layout needed to resize when the virtual keyboard appeared.

## Root cause

`Layout.tsx` tracked `visualViewport` inline for the keyboard resize behavior and had no native keyboard event path in that code.

## Fix

`Layout.tsx` installs `useAppSquishHandlers` and uses the virtual keyboard visibility state. The web path tracks visual viewport changes, while the native path uses Tauri keyboard events to adjust the layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
