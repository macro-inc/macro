---
pr: 8129
title: "fix(sheets): keep cross-sheet formula references working from any row"
date: 2026-10-16
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/editor-interactions.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/core/formula-reference.test.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.test.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.ts"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(sheets): keep cross-sheet formula references working from any row

[#8129](https://github.com/macro-inc/macro/pull/8129), merged 2026-10-16.

## Symptom

Switching to a shorter sheet while typing a formula could cancel the draft before a cross-sheet reference was inserted.

## Root cause

The grid controller's row-count guard could run during a tab change before the new selection was restored. It interpreted the old row index as a deleted selection.

## Fix

`create-grid-controller.ts` lets tab changes manage selection bounds without canceling a formula awaiting a cross-sheet reference. `SpreadsheetEditor.tsx` reveals the new sheet's own selection after switching.

## How it was found

A spreadsheet reproduction switched to another sheet while the formula awaited a comparison operand.

## Prevention

`apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.test.ts` and the spreadsheet browser interaction suite cover cross-sheet formula editing.

## Prior art

None found.
