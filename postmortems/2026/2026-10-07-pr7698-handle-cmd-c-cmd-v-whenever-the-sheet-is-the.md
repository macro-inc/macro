---
pr: 7698
title: "fix(sheets): handle Cmd+C / Cmd+V whenever the sheet is the active block"
date: 2026-10-07
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/SpreadsheetBlock.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "apps/web/src/features/block-spreadsheet/core/clipboard-scope.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/clipboard-scope.ts"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
severity: user-facing
source: enriched
---

# fix(sheets): handle Cmd+C / Cmd+V whenever the sheet is the active block

[#7698](https://github.com/macro-inc/macro/pull/7698), merged 2026-10-07.

## Symptom

Spreadsheet copy, cut, and paste shortcuts stopped working when focus was on the toolbar, header, or another part of the active sheet outside the grid.

## Root cause

`SpreadsheetGrid` attached the clipboard handlers only to the grid element.

## Fix

`SpreadsheetGrid.tsx` shares the clipboard handlers with document listeners that check focus, selection, and editing state. `SpreadsheetBlock.tsx` supplies ownership rules from `clipboard-scope.ts` to prevent the sheet from handling unrelated events.

## How it was found

_not recorded_

## Prevention

`SpreadsheetGrid.test.tsx` checks clipboard shortcuts with focus outside the grid but inside its block.

## Prior art

- [#7680](https://github.com/macro-inc/macro/pull/7680): Addressed keyboard focus entering the spreadsheet grid.
