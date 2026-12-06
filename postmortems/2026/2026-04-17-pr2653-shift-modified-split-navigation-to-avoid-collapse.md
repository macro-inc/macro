---
pr: 2653
title: "fix(hotkeys): shift-modified split navigation to avoid collapse/expand conflict"
date: 2026-04-17
area: "hotkeys"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "js/app/packages/app/component/settings/Shortcuts.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitPanel.tsx"
  - "js/app/packages/app/component/split-layout/registerSplitHotkeys.ts"
severity: user-facing
source: enriched
---

# fix(hotkeys): shift-modified split navigation to avoid collapse/expand conflict

[#2653](https://github.com/macro-inc/macro/pull/2653), merged 2026-04-17.

## Symptom

The split navigation shortcuts conflicted with list expand and collapse. Shift+Escape could also fail to open Spotlight.

## Root cause

Split focus and list expansion reused the same unmodified keys. The Spotlight condition captured `globalSplitManager()` before the manager was available.

## Fix

The split shortcuts use Shift-modified navigation keys, while `use-soup-navigation-hotkeys.ts` leaves unmodified keys for list expansion and collapse. The Spotlight condition reads the split manager when evaluated. `SoupChatInput.tsx` also gates its background hint on focus, and `Shortcuts.tsx` updates the listed commands.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
