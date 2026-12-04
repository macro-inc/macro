---
pr: 6600
title: "Fix spreadsheet keyboard, formatting, and cross-sheet editing"
date: 2026-09-18
area: "unknown"
crates:
  - "spreadsheet"
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.test.tsx"
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.tsx"
  - "apps/web/src/features/block-spreadsheet/browser-test/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/colors.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/browser-test/editor-interactions.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/browser-test/fixture.tsx"
  - "apps/web/src/features/block-spreadsheet/browser-test/formatting.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetSheetTabs.tsx"
  - "apps/web/src/features/block-spreadsheet/components/cell-colors.test.ts"
  - "apps/web/src/features/block-spreadsheet/components/cell-colors.ts"
  - "apps/web/src/features/block-spreadsheet/core/cell-input.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/cell-input.ts"
  - "apps/web/src/features/block-spreadsheet/core/formula-reference.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/formula-reference.ts"
  - "apps/web/src/features/block-spreadsheet/core/selection-formatting.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/selection-formatting.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.test.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-spreadsheet-store.ts"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "apps/web/src/lib/core/util/isEditableInput.ts"
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/spreadsheet/src/ai-formatting.test.ts"
  - "packages/spreadsheet/src/ai-workbook.test.ts"
  - "packages/spreadsheet/src/cell-copy.test.ts"
  - "packages/spreadsheet/src/cell-copy.ts"
  - "packages/spreadsheet/src/fill-series.ts"
severity: user-facing
source: enriched
---

# Fix spreadsheet keyboard, formatting, and cross-sheet editing

[#6600](https://github.com/macro-inc/macro/pull/6600), merged 2026-09-18.

## Symptom

Spreadsheet typing and arrow keys could escape to app navigation, and formatting mixed or whole-column selections behaved inconsistently. Direct percentage entry also used the wrong scale.

## Root cause

Grid selection did not consistently own the keyboard, and direct editor parsing shared fractional percentage semantics with imported numeric values.

## Fix

The spreadsheet grid keeps keyboard ownership and applies formatting consistently across selections. Editor input interprets typed percentages as percentage points, and formula editing stays attached to its originating sheet during cross-sheet reference picking. `ViewBreadcrumbs.tsx` also gives overlapping outlets distinct DOM roots.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-spreadsheet/browser-test/` adds editor interaction, formatting, and color coverage. The spreadsheet unit tests cover inputs, references, selection formatting, and fill, and `apps/web/src/components/view-shell/ViewBreadcrumbs.test.tsx` covers the overlapping outlets.

## Prior art

None found.
