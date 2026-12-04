---
pr: 4842
title: "fix(themes): reflect cmdk in theme settings"
date: 2026-07-14
area: "themes"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/theme/utils/themeUtils.ts"
severity: user-facing
source: enriched
---

# fix(themes): reflect cmdk in theme settings

[#4842](https://github.com/macro-inc/macro/pull/4842), merged 2026-07-14.

## Symptom

A theme selected through the command menu reverted after refresh.

## Root cause

The command menu and Appearance settings used different theme application paths. Only the settings path pinned the theme for its light or dark mode.

## Fix

`themeUtils.ts` exports `pinTheme` for both `GlobalHotkeys.tsx` and `Appearance.tsx`. The shared function persists the selected theme for its mode and switches to that mode.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4814](https://github.com/macro-inc/macro/pull/4814): reorganized the Appearance theme settings that now share the pinning function.
