---
pr: 4797
title: "fix(settings): swap theme action button order"
date: 2026-07-14
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Appearance.tsx"
severity: user-facing
source: enriched
---

# fix(settings): swap theme action button order

[#4797](https://github.com/macro-inc/macro/pull/4797), merged 2026-07-14.

## Symptom

Theme action pills in Appearance showed Copy before Edit.

## Root cause

The render order in `ThemePillActions` placed `CopyThemeButton` first.

## Fix

Render `EditThemeButton` before `CopyThemeButton` in `features/settings/Appearance.tsx`. This reverses their display order.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4768](https://github.com/macro-inc/macro/pull/4768): Added the Copy and Edit buttons to the theme pills.
