---
pr: 1681
title: "fix(soup): hotkeys registered to split aren't disposed when closing soup"
date: 2026-02-25
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/use-entity-action-hotkeys.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "js/app/packages/app/component/property-edit-modal/hooks/usePropertyEditorHotkeys.ts"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/types.ts"
severity: user-facing
source: backfilled
---

# fix(soup): hotkeys registered to split aren't disposed when closing soup

[#1681](https://github.com/macro-inc/macro/pull/1681), merged 2026-02-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Adds a `createHotkeyGroup` util to group up hotkey registrations and handle disposing them all at once
- Updates hotkey registrations in `soup-view` to use groups and dispose all hotkeys when soup is cleaned up
- Leaves the `escape` hotkey undisposed but fixes the condition that may have been capturing the hotkey event and preventing other escape handlers from triggering. Adds a check to only handle the clear selection state when the split is soup

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
