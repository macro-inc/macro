---
pr: 12327
title: "fix(desktop): attach a hotkey DOM scope once when its ref re-runs"
date: 2026-11-27
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/dom-scope-reattach.test.tsx"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(desktop): attach a hotkey DOM scope once when its ref re-runs

[#12327](https://github.com/macro-inc/macro/pull/12327), merged 2026-11-27.

## Symptom

Opening or closing the Email Save View dialog could log a duplicate hotkey scope warning.

## Root cause

Tooltip state reran the button ref on the same element. `useHotkeyDOMScope` treated that scope's existing attribute as a conflict.

## Fix

Allow the same scope to reattach in `core/hotkey/hotkeys.ts` by restoring its focus listener without relinking the scope. Keep the warning for a different scope ID.

## How it was found

_not recorded_

## Prevention

`core/hotkey/dom-scope-reattach.test.tsx` covers same-scope attachment and distinct-scope conflicts.

## Prior art

None found.
