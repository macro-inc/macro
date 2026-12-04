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
source: backfilled
---

# fix(sheets): keep cross-sheet formula references working from any row

[#8129](https://github.com/macro-inc/macro/pull/8129), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Clicking another sheet's tab while typing a formula sometimes dropped the edit, so no reference was inserted. Jackson hit this in a financial-model stress test (`=IF(D2 <`, click another sheet's tab, click a cell). The reference-slot logic already accepted the position after `<`. The real cause was a race between two reactions to the tab change:

- The grid controller has a guard that ends the draft when the shown sheet loses the selected row (undo, remote layout change). A tab change also changes the row count. When the guard ran before the tab-change handler restored the new sheet's selection, it saw the old row past the shorter sheet's end. It then cancelled the edit and bounced back to the original sheet.
- Whether the guard ran first depended on Solid's observer order, which shifts as effects re-run. That made the bug intermittent. It also only affected formulas below row 200, since every sheet has at least 200 rows. Long schedules in financial models routinely go past that.

Once the draft survived, a second problem showed. While a formula was being edited, the other sheet opened at the previous sheet's scroll offset, so the target cells could be off screen. Pressing Enter returned to the original sheet without scrolling to the formula's cell.

[cross_sheet_reference_after_comparison_operator.mp4](https://cursor.com/agents/bc-c5dba624-1cc0-4083-a48d-c4eb6222a0a5/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcross_sheet_reference_after_comparison_operator.mp4)

[Formula committed on Sheet1 C250 after picking B4 on Other Sheet](https://cursor.com/agents/bc-c5dba624-1cc0-4083-a48d-c4eb6222a0a5/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcross_sheet_formula_committed_on_sheet1.webp)

## Fix

- `primitives/create-grid-controller.ts`: the row-count guard now ignores changes that come with a tab change. The tab-change handler already bounds the new sheet's selection, and it decides whether a cross-sheet draft survives.
- `views/SpreadsheetEditor.tsx`: after every active-sheet change, the view scrolls to that sheet's own selection. This covers picking from another sheet and returning on Enter or Escape, and replaces the separate reveals in the tab-click, add-sheet, and duplicate-sheet handlers.
- Tests:
  - A controller regression test for a draft on row 250 picking from a 200-row sheet. It fails without the fix, bouncing back and dropping the draft.
  - Reference-slot cases after `<`, `<=`, `>=`, `<>`, and `=`.
  - A Playwright regression that types `IF` formulas ending in `<`, `>=`, and `<>` below row 200, picks B4 on a shorter sheet, and checks Enter commits each to its original cell with the calculated result.
- Docs: the spreadsheet README, the browser-test README, and the agent guide's cross-sheet reference section.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-c5dba624-1cc0-4083-a48d-c4eb6222a0a5?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c5dba624-1cc0-4083-a48d-c4eb6222a0a5&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-spreadsheet/browser-test/README.md`
- `apps/web/src/features/block-spreadsheet/browser-test/editor-interactions.browser.e2e.ts`
- `apps/web/src/features/block-spreadsheet/core/formula-reference.test.ts`
- `apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.test.ts`

## Prior art

_not recorded_
