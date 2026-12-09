---
pr: 7680
title: "fix(sheets): focus the grid when a spreadsheet loads"
date: 2026-10-07
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/SpreadsheetBlock.tsx"
  - "apps/web/src/features/block-spreadsheet/SpreadsheetDemo.tsx"
  - "apps/web/src/features/block-spreadsheet/browser-test/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/initial-focus.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(sheets): focus the grid when a spreadsheet loads

[#7680](https://github.com/macro-inc/macro/pull/7680), merged 2026-10-07.

## Symptom

A newly opened spreadsheet highlighted A1 but did not accept typing or grid shortcuts
until the user clicked it.

## Root cause

The spreadsheet block and demo did not pass the existing `autoFocus` prop to
`SpreadsheetEditor`.

## Fix

`apps/web/src/features/block-spreadsheet/SpreadsheetBlock.tsx` and `SpreadsheetDemo.tsx`
enable autofocus for eligible opens. `views/SpreadsheetEditor.tsx` checks where focus is
when loading finishes so it preserves focus already moved to a dialog or another
control.

## How it was found

A delayed-load browser regression reproduced typing into the unfocused grid.

## Prevention

`apps/web/src/features/block-spreadsheet/browser-test/initial-focus.browser.e2e.ts`
covers immediate entry into A1 and keeping focus on a control reached during loading.

## Prior art

None found.
