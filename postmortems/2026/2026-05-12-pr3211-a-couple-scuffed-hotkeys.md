---
pr: 3211
title: "fix(ui): a couple scuffed hotkeys"
date: 2026-05-12
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/EntitySelectionToolbarModal.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/core/hotkey/hotkeys.test.ts"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/tokens.ts"
  - "js/app/packages/core/hotkey/types.ts"
  - "js/app/packages/ui/components/HoverCard.tsx"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(ui): a couple scuffed hotkeys

[#3211](https://github.com/macro-inc/macro/pull/3211), merged 2026-05-12.

## Symptom

Some shortcut hints displayed the global command-menu shortcut instead of the actual action.

## Root cause

The entity selection toolbar and soup chat input rendered `TOKENS.global.commandMenu` for unrelated actions. `registerHotkey` did not expose a formatted shortcut from the registration.

## Fix

Display Escape in `EntitySelectionToolbarModal.tsx` and Command+Enter in `SoupChatInput.tsx`. Return a formatted `hotkey()` accessor from `registerHotkey` and use it for command menu navigation and soup search hints.

## How it was found

_not recorded_

## Prevention

Update the registration test data in `core/hotkey/hotkeys.test.ts` for the new accessor.

## Prior art

None found.
