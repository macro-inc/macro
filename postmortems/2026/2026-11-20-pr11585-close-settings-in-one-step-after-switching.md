---
pr: 11585
title: "fix(desktop): close settings in one step after switching settings pages"
date: 2026-11-20
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/SettingsState.close.test.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.test.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.tsx"
severity: user-facing
source: enriched
---

# fix(desktop): close settings in one step after switching settings pages

[#11585](https://github.com/macro-inc/macro/pull/11585), merged 2026-11-20.

## Symptom

After visiting several Settings pages, Escape or the close shortcut stepped back through each page instead of closing Settings.

## Root cause

`closeSettings` in `SettingsState.tsx` went back one history entry, and every Settings page added one entry.

## Fix

Use `goBackTo` to skip to the nearest entry outside Settings. Keep the default-route fallback when the split has no earlier non-Settings entry.

## How it was found

A reported shortcut failure was reproduced before the fix.

## Prevention

`SettingsState.close.test.tsx` covers the split history behavior, and `SettingsState.test.tsx` updates the settings entry point checks.

## Prior art

None found.
