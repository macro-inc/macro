---
pr: 8126
title: "fix(sheets): make gridlines visible and save them per sheet"
date: 2026-10-16
area: "sheets"
crates:
  - "spreadsheet"
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetActionMenus.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetSkeleton.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetToolbar.test.tsx"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "docs/agent-guide/documents.md"
  - "packages/spreadsheet/src/workbook-metadata.ts"
severity: user-facing
source: backfilled
---

# fix(sheets): make gridlines visible and save them per sheet

[#8126](https://github.com/macro-inc/macro/pull/8126), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Feedback from the financial-spreadsheet stress test said gridlines are too light and hard to see. In Macro Dark the grid drew `edge-muted` (`#191919`) on a `#0f0f0f` cell, a 1.09:1 contrast, which is effectively invisible on a dense sheet. Each theme hardcoded its own `edge-muted`, so contrast ranged from 1.09:1 to 1.54:1 depending on the theme. Separately, **View options → Gridlines** was a local toggle shared by every sheet and lost on reload, and Excel files saved with gridlines hidden still showed them, even though we already imported and exported that flag.

## Fix

Gridlines are now the app's ink at 12% over the cell, so they follow every theme, including the dimmed inactive split. On white this gives `#e2e2e2`, which is Google Sheets' gridline color (`#e2e3e3`). Measured on rendered pixels:

| Theme | Mode | Cell | Before | After |
| --- | --- | --- | --- | --- |
| Macro Light | light | `#ffffff` | `#e4e4e4` (1.27:1) | `#e2e2e2` (1.30:1) |
| Macro Dark | dark | `#0f0f0f` | `#191919` (1.09:1) | `#2c2c2c` (1.37:1) |
| Paper | light | `#fdfbf8` | `#e4dfda` (1.28:1) | `#e2dfdc` (1.28:1) |
| Lapis | light | `#f5f7fa` | `#dde2e6` (1.22:1) | `#dadddf` (1.27:1) |
| Satsuma | light | `#efeae2` | `#e6dcd0` (1.13:1) | `#ded6ce` (1.20:1) |
| Flora | light | `#f3f2ec` | `#d3ceb9` (1.41:1) | `#dadbd4` (1.24:1) |
| Void | dark | `#141414` | `#222222` (1.16:1) | `#2e2e2e` (1.36:1) |
| Moon | dark | `#101419` | `#20242b` (1.19:1) | `#2a2e33` (1.35:1) |
| Spirit | dark | `#16151c` | `#27252e` (1.20:1) | `#2f2e35` (1.35:1) |
| Ember | dark | `#1a1512` | `#2b2521` (1.20:1) | `#342f2b` (1.37:1) |
| Gruvbox | dark | `#32302f` | `#3c3836` (1.13:1) | `#4a4741` (1.42:1) |
| Rain | dark | `#001620` | `#2b393c` (1.54:1) | `#1b303a` (1.35:1) |

Macro Light was already at Sheets parity and barely changes. Dark themes gain the most. Flora and Rain come down slightly from unusually strong edge tokens to the same level as every other theme.

The gridline visibility setting now lives in the sheet's existing `metadata.gridlines` field, the same field Excel's `showGridLines` imports into and exports from:

```
View options → Gridlines ──setMetadata──▶ spreadsheetSheetMetadata[activeSheet].gridlines = false
                                             │  (Loro commit: synced, undoable)
SpreadsheetGrid ◀── activeSheet().metadata?.gridlines !== false
xlsx import/export ◀──▶ <sheetView showGridLines="0">
```

[Macro Dark before and after](https://cursor.com/agents/bc-67802ba6-c6fa-411f-813b-47feb2ce093c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgridlines-macro-dark-before-after.png)
[Macro Light before and after](https://cursor.com/agents/bc-67802ba6-c6fa-411f-813b-47feb2ce093c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgridlines-macro-light-before-after.png)

Gridlines hidden on Sheet1; Sheet2 keeps them:

[Gridlines hidden on Sheet1](https://cursor.com/agents/bc-67802ba6-c6fa-411f-813b-47feb2ce093c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgridlines-hidden-on-sheet1.png)
[Gridlines shown on Sheet2](https://cursor.com/agents/bc-67802ba6-c6fa-411f-813b-47feb2ce093c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgridlines-shown-on-sheet2.png)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.browser.e2e.ts`
- `apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx`
- `apps/web/src/features/block-spreadsheet/components/SpreadsheetToolbar.test.tsx`

## Prior art

_not recorded_
