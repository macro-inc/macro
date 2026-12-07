---
pr: 3283
title: "fix(ui): toasts, settings"
date: 2026-05-14
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/app/component/settings/Shortcuts.tsx"
  - "js/app/packages/core/constant/SettingsState.tsx"
  - "js/app/packages/core/constant/featureFlags.ts"
  - "js/app/packages/ui/components/Keyboard.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(ui): toasts, settings

[#3283](https://github.com/macro-inc/macro/pull/3283), merged 2026-05-14.

## Symptom

_not recorded_

## Root cause

`Root` mounted the toast region on mobile unconditionally. The settings opener used `replaceOrInsertSplit`.

## Fix

`Root.tsx` gates mobile toasts on `ENABLE_MOBILE_TOAST`. `SettingsState.tsx` opens settings with `insertSplit`, and `Shortcuts.tsx` takes over the shortcut definitions and rendering.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
