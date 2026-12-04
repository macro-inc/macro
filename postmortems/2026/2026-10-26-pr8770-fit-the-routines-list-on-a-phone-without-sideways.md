---
pr: 8770
title: "fix(routines): fit the routines list on a phone without sideways scroll"
date: 2026-10-26
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/SearchBar.tsx"
  - "apps/web/src/features/routines/components/routine-row.tsx"
  - "apps/web/src/features/routines/components/routines-list.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(routines): fit the routines list on a phone without sideways scroll

[#8770](https://github.com/macro-inc/macro/pull/8770), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

On a phone the Routines list (Agents > Routines, and Settings > Routines since #8769) kept its desktop grid, a 740px minimum width, so it scrolled sideways at 390px. Its search box also showed a "Ctrl F" keyboard hint, which means nothing on a touch screen.

## Fix

- `routines-list.tsx`, `routine-row.tsx`: the list is a named container (`@container/routines`). Below 760px of list width it hides the column headers and **Created by** (always "You" in this owner-only list) and collapses each row to one line: name, status, the model or agent icon, and the **Enabled** checkbox. The model name and the Enabled label stay as accessible names. This follows the Tasks grid, which collapses its columns with container queries rather than a touch check, so a narrow desktop split gets the same layout. Rows take the 44px touch height.
- `SearchBar.tsx`: the keyboard hint hides on touch devices (`touch:hidden`), as keyboard hints do in the channels rail and the split header. Because the fix is in the shared component, the Projects, CRM and Calendar search boxes also stop showing "Ctrl F" on touch; the shortcut itself still works with a hardware keyboard.
- Agent guide: the routines navigation section describes the narrow layout.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
