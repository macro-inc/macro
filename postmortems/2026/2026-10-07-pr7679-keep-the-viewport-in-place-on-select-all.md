---
pr: 7679
title: "fix(sheets): keep the viewport in place on select all"
date: 2026-10-07
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/browser-test/editor-interactions.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
severity: user-facing
source: enriched
---

# fix(sheets): keep the viewport in place on select all

[#7679](https://github.com/macro-inc/macro/pull/7679), merged 2026-10-07.

## Symptom

Cmd/Ctrl+A selected the entire spreadsheet and jumped the viewport to the bottom-right cell.

## Root cause

The keydown wrapper in `SpreadsheetGrid.tsx` revealed the new selection focus, and selection of the entire grid puts that focus on the last cell.

## Fix

The wrapper identifies the select-all shortcut before dispatch. It skips revealing the focus for that shortcut so the full selection leaves the viewport in place.

## How it was found

The new unit and browser tests reproduced the jump before the fix.

## Prevention

`apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx` checks the full selection without scrolling. `apps/web/src/features/block-spreadsheet/browser-test/editor-interactions.browser.e2e.ts` verifies both viewport offsets.

## Prior art

None found.
