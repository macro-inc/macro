---
pr: 1046
title: "fix: quick dialog fix"
date: 2026-01-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/core/component/ClippedPanel.tsx"
  - "js/app/packages/core/component/DialogWrapper.tsx"
  - "js/app/packages/core/component/Hotkey.tsx"
severity: user-facing
source: enriched
---

# fix: quick dialog fix

[#1046](https://github.com/macro-inc/macro/pull/1046), merged 2026-01-15.

## Symptom

_not recorded_

## Root cause

`DialogWrapper.tsx` used a fixed 160 px top margin for all viewport sizes, and `Hotkey.tsx` resolved the token shortcut outside a reactive memo.

## Fix

`DialogWrapper.tsx` uses a smaller top margin on mobile and constrains the panel to the viewport with 16 px of horizontal clearance. `Hotkey.tsx` memoizes token resolution so the rendered shortcut follows the token.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
