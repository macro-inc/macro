---
pr: 3210
title: "fix(ui): hotkey tokens and hovercard"
date: 2026-05-12
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/core/hotkey/tokens.ts"
  - "js/app/packages/ui/components/HoverCard.tsx"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(ui): hotkey tokens and hovercard

[#3210](https://github.com/macro-inc/macro/pull/3210), merged 2026-05-12.

## Symptom

Shortcut hints could show the command-menu shortcut for unrelated launcher or sidebar actions.

## Root cause

`Launcher.tsx` and the sidebar used command-menu tokens as placeholders in their `Hotkey` components.

## Fix

`tokens.ts` adds sidebar navigation tokens, and `sidebar.tsx` uses those tokens with the sidebar leader where appropriate. `Launcher.tsx` displays Shift directly, and `HoverCard.tsx` switches its hover overlay to a Kobalte tooltip.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
