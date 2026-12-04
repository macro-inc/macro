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
source: backfilled
---

# fix(hotkeys): shift-modified split navigation to avoid collapse/expand conflict

[#2653](https://github.com/macro-inc/macro/pull/2653), merged 2026-04-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Split navigation: h/l collided with list collapse/expand, so split focus moved to shift+H/shift+L and shift+←/shift+→.
  - Close split hotkey: temporarily swapped from cmd+esc → opt+esc to work around your Karabiner-level interception.
  - Preview panel enter/exit: removed. Bare h/l/arrows are now purely collapse/expand, and the unused previewPanelRef plumbing was deleted.
  - Spotlight fix: shift+esc now actually fires — globalSplitManager() was being captured eagerly (as undefined) at panel-render time; moved the call into the
  condition closure.
  - AI chat "Background" hint: only highlights when that specific chat input has focus, so cmd-anything elsewhere no longer flashes the hint. Listeners are
  properly cleaned up.
  - Sidebar "New Split" label: shows \ instead of ⌘\.
  - Shortcuts settings panel rework: sections trimmed to Core / Unified List / Splits (dropped stale Filtering + Miscellaneous), defunct entries removed (filter
   hotkeys, escape-closes-split, cmd+/), descriptions corrected (enter = open in current split, added shift+enter, click/shift-click, cmd+j renamed to "Focus AI
   chat"), inline g → i Kbd example added, spacing tightened.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
