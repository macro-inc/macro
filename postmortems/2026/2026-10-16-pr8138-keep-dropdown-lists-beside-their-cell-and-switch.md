---
pr: 8138
title: "fix(sheets): keep dropdown lists beside their cell and switch in one click"
date: 2026-10-16
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/dropdowns.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.mobile.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/CellListMenu.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(sheets): keep dropdown lists beside their cell and switch in one click

[#8138](https://github.com/macro-inc/macro/pull/8138), merged 2026-10-16.

## Symptom

Spreadsheet cell lists could overlap the edited cell or nearby controls, and switching to another dropdown cell could require two clicks.

## Root cause

The list was anchored to the small arrow instead of the cell. Grid presses dismissed the current list without handing off to the next cell.

## Fix

In `CellListMenu.tsx`, the dropdown anchors to the cell with alternate placements and uses a surface without mobile blur. `SpreadsheetGrid.tsx` switches an open list directly to another eligible cell and clears it on other presses.

## How it was found

The issues were reproduced in the spreadsheet browser fixture.

## Prevention

No new regression test added.

## Prior art

None found.
