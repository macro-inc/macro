---
pr: 3022
title: "fix[mobile]: autofocus search input"
date: 2026-05-04
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileSearch.tsx"
  - "js/app/packages/core/component/Tabs.tsx"
  - "js/app/packages/core/directive/focusInput.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: autofocus search input

[#3022](https://github.com/macro-inc/macro/pull/3022), merged 2026-05-04.

## Symptom

The mobile search input did not reliably receive focus when opened.

## Root cause

The `focusInput` click handler could return before `triggerFocusInput` when the input target was absent.

## Fix

`focusInput.ts` delegates directly to `triggerFocusInput`, and `MobileSearch.tsx` prevents touch interactions with the category controls from pulling focus away. The category controls now use the shared `Tabs` component.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
