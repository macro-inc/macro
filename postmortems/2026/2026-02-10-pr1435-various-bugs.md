---
pr: 1435
title: "fix(soup): various bugs"
date: 2026-02-10
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/PreviewPanel.tsx"
  - "js/app/packages/app/component/next-soup/filters/filters.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "js/app/packages/block-project/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(soup): various bugs

[#1435](https://github.com/macro-inc/macro/pull/1435), merged 2026-02-10.

## Symptom

Soup header navigation and project filtering were broken, and previews could recurse. The new-split hotkey could replace the current split.

## Root cause

The new-split handlers in `GlobalHotkeys.tsx` permitted duplicates but omitted `preferNewSplit`.

## Fix

Share a new-split handler that sets `preferNewSplit`. Throttle preview selection in `PreviewPanel.tsx` and update Soup navigation and project filtering in the view and project block.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1399](https://github.com/macro-inc/macro/pull/1399): Earlier fixes to the new Soup view and its controls.
