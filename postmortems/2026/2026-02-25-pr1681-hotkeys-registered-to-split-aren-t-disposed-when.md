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
source: enriched
---

# fix(soup): hotkeys registered to split aren't disposed when closing soup

[#1681](https://github.com/macro-inc/macro/pull/1681), merged 2026-02-25.

## Symptom

Soup shortcuts could remain active after navigating a split away from Soup. Its Escape handler could prevent another Escape action.

## Root cause

Soup's split-scoped bindings outlived the view, and the Escape handler could clear selection without verifying that the split still showed Soup.

## Fix

`use-entity-action-hotkeys.ts` and the Soup view register bindings in groups that can be disposed at cleanup. The Escape handler also checks that the split shows Soup before clearing selection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
