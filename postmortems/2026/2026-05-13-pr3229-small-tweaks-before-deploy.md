---
pr: 3229
title: "fix(ui): small tweaks before deploy"
date: 2026-05-13
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/app/component/settings/Audio.tsx"
  - "js/app/packages/app/component/settings/UI.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/theme/components/ThemeList.tsx"
  - "js/app/packages/theme/signals/themeSignals.ts"
  - "js/app/packages/ui/components/Layer.tsx"
  - "js/app/packages/ui/components/Tooltip.tsx"
  - "js/app/packages/ui/signals/signals.ts"
  - "js/app/packages/ui/utils/monochromeIcons.ts"
severity: user-facing
source: enriched
---

# fix(ui): small tweaks before deploy

[#3229](https://github.com/macro-inc/macro/pull/3229), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In `Layout.tsx`, the desktop sidebar starts slim. `Appearance.tsx` adds a UI settings tab for icon and tooltip toggles, and `GlobalHotkeys.tsx` removes the old monochrome-icon shortcut. `app/index.css` updates entity color tokens.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
