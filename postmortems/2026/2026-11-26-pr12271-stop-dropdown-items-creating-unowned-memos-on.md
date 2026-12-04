---
pr: 12271
title: "fix(desktop): stop dropdown items creating unowned memos on select"
date: 2026-11-26
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): stop dropdown items creating unowned memos on select

[#12271](https://github.com/macro-inc/macro/pull/12271), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-40: Selecting a Dropdown menu item logs Solid 'computations created outside a createRoot' (closeOnSelect memo leak)

## Fix

`Dropdown.Item` and `Dropdown.CheckboxItem` passed `closeOnSelect` as a JSX ternary, which Solid compiles into a getter that creates a memo; Kobalte reads it inside its select handler, outside any owner, so every selection leaked a memo and logged the warning. The value now comes from a plain function, with the same shift-to-keep-open behavior.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-40-dropdown-memo/evidence/after-unit.txt`: Dropdown, selection utility and ListDropdowns tests, 86 passed, no warning
- **Checks:** `just check`, `bun type-check` (apps/web), `vitest` on `Dropdown.test.tsx`, `src/components/ui/utils` and `ListDropdowns.test.tsx` (covers Shift keeping the menu open)

## Prior art

_not recorded_
