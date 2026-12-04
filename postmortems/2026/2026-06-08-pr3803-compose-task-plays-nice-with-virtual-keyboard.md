---
pr: 3803
title: "fix(mobile): compose task plays nice with virtual keyboard"
date: 2026-06-08
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/PopoverSplitRenderer.tsx"
  - "js/app/packages/property/src/core/Root.tsx"
  - "js/app/packages/property/src/editors/selectors/PropertyOptionSelector.tsx"
  - "js/app/packages/ui/components/Dialog.tsx"
  - "js/app/packages/ui/components/HoverCard.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): compose task plays nice with virtual keyboard

[#3803](https://github.com/macro-inc/macro/pull/3803), merged 2026-06-08.

## Symptom

Task composer property popups could open toward the visible virtual keyboard.

## Root cause

Property editor popups used bottom placement without checking keyboard visibility.

## Fix

Use top-start placement while the keyboard is visible in `js/app/packages/property/src/core/Root.tsx` and the property option selector. Remove the keyboard-height bottom offset from `PopoverSplitRenderer.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
