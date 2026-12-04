---
pr: 12464
title: "fix(desktop): stop create menus from leaking unowned Solid computations"
date: 2026-11-30
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Button.test.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/components/view-shell/ViewCreateButton.test.tsx"
  - "apps/web/src/components/view-shell/ViewCreateButton.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): stop create menus from leaking unowned Solid computations

[#12464](https://github.com/macro-inc/macro/pull/12464), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-56: Opening or closing a view's New create menu logs Solid 'computations created outside a createRoot' warnings

## Fix

`ViewCreateButton` passed its tooltip as a conditional JSX expression, and Kobalte triggers pass `Button` a conditional `disabled`; Solid compiles both into getters that create a memo on every read, and Tooltip and Button read them from event handlers outside any root. The tooltip now comes from a plain accessor, and Button memoizes its `unavailable` state under the component, so those handlers read cached values.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-56/evidence/after-native.json` (same native session and steps): 0 warnings on open and close for the Tasks, Drive, Calendar and Customers create menus, through the task composer and Ctrl+K, and the stack hook records none.
- **Checks:** `just check`, `bun run type-check`, `bunx vitest run src/components/ui src/components/view-shell` (369 tests, including the new `ViewCreateButton.test.tsx` and a new Button key-handler test)

## Prior art

_not recorded_
