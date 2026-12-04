---
pr: 8127
title: "fix(sheets): keep a cell's fill and font while it is selected or edited"
date: 2026-10-16
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/formatting.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/FormulaInput.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/FormulaInput.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(sheets): keep a cell's fill and font while it is selected or edited

[#8127](https://github.com/macro-inc/macro/pull/8127), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

MACRO-3883. From the financial-spreadsheet stress test feedback: a styled cell reverts to default styling (font and fill color) as soon as it is selected or edited. Excel and Sheets keep the cell's own styling and only draw the selection.

Two things caused it:

- The in-cell editor painted `bg-panel` with `text-ink`, `font-normal` and `text-left` over the cell, so editing showed a plain panel cell with default ink, weight and alignment.
- The range overlay's 10% accent tint covered the active cell too, so even a single selected cell was shaded.

[Before and after: unselected, selected, range and editing states of a styled cell](https://cursor.com/agents/bc-4b839d9a-fe78-4791-83ed-bb411cc64cce/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsheets-selection-styling-before-after.png)

## Fix

```
range overlay (z-1)            active outline (z-2)
+-----------+-----------+      +-----------+
|  (hole)   | tint 10%  |      | 2px border|  draws the edge the hole removed
+-----------+-----------+      +-----------+
| tint 10%  | tint 10%  |
+-----------+-----------+
```

The range tint gets an even-odd `clip-path` with a hole at the active cell, so other cells in a range keep a translucent tint over their own fill while the active cell is untouched. The cell editor inherits the cell's look through CSS instead of hard-coding the panel theme.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-spreadsheet/browser-test/README.md`
- `apps/web/src/features/block-spreadsheet/browser-test/formatting.browser.e2e.ts`
- `apps/web/src/features/block-spreadsheet/components/FormulaInput.test.tsx`

## Prior art

_not recorded_
