---
pr: 2942
title: "fix(mobile): mobile drawer not opening on android"
date: 2026-04-29
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDrawer.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): mobile drawer not opening on android

[#2942](https://github.com/macro-inc/macro/pull/2942), merged 2026-04-29.

## Symptom

The mobile drawer failed to open on Android.

## Root cause

The fixed bottom offset referenced `--virtual-keyboard-height`, which was unset on Android.

## Fix

In `MobileDrawer.tsx`, use `var(--virtual-keyboard-height,0)` for the bottom offset. The drawer gets a valid position even when the keyboard variable is absent.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2476](https://github.com/macro-inc/macro/pull/2476): It previously changed the keyboard-aware sizing of the same drawer.
