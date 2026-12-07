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
source: enriched
---

# fix(sheets): keep a cell's fill and font while it is selected or edited

[#8127](https://github.com/macro-inc/macro/pull/8127), merged 2026-10-16.

## Symptom

Selecting or editing a styled spreadsheet cell changed its visible fill and typography.

## Root cause

In `SpreadsheetGrid.tsx`, the selection tint covered the active cell and the in-cell editor painted hardcoded defaults over its style.

## Fix

Clip the active cell out of the range tint and inherit the cell's styling in the editor. In `FormulaInput.tsx`, hide raw glyphs behind the syntax overlay while retaining the inherited text and caret colors.

## How it was found

The styling change was reported during a spreadsheet stress test.

## Prevention

Add pixel and editor-style checks in `formatting.browser.e2e.ts` and inherited color checks in `FormulaInput.test.tsx`.

## Prior art

None found.
