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
source: backfilled
---

# fix(sheets): focus the grid when a spreadsheet loads

[#7680](https://github.com/macro-inc/macro/pull/7680), merged 2026-10-07.

## Symptom

When a spreadsheet opens, A1 is highlighted, but the grid never had keyboard focus. Typing (e.g. "month") or using Sheets-style shortcuts did nothing until the user clicked a cell. `SpreadsheetEditor` already had an `autoFocus` prop, but only the browser test fixture passed it; `SpreadsheetBlock` and the spreadsheet demo did not.

## Root cause

_not recorded_

## Fix

- `SpreadsheetBlock` now passes `autoFocus={canAutofocus && !navigatedFromJK()}`. This is the same rule the markdown, database, channel and chat blocks use: no autofocus in inline previews or when the sheet was opened by J/K list navigation.
- `SpreadsheetDemo` autofocuses unless it is shown as an inline preview.
- The workbook loads asynchronously, so `SpreadsheetEditor` only takes focus when focus is still on the page body or on a container of the grid. A dialog (e.g. `?share=true`) or a control the user reached while the sheet was loading keeps focus.
- Updated the spreadsheet section of `docs/AGENT_GUIDE/documents.md` and the browser-test README.

## How it was found

_not recorded_

## Prevention

- Added the Playwright test `browser-test/initial-focus.browser.e2e.ts`:
  - It types `month` right after a delayed load and expects A1 = `month`, with the selection moving to A2. **This failed before the fix** (the grid was not focused) and passes after it.
  - It focuses the "Go to cell" box while the sheet is still loading and checks that it keeps focus after load. Passes.
- Full desktop spreadsheet browser suite, without the collaboration suite, which needs the Rust sync worker build: 49 passed, 1 failed. The failing test, `chart-types` "more chart types…", times out waiting for the "Filled radar" menu item to stop moving. It fails the same way without this change, so it was already broken.
- `vitest run src/features/block-spreadsheet`: 711 passed.
- `just check` passes. `tsc` type-check passes.

Macro task: [sheets] Typing into the highlighted cell on load does nothing


<div><a href="https://cursor.com/agents/bc-da45fe79-562b-4c94-b5d4-72d7cb3cf588?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-da45fe79-562b-4c94-b5d4-72d7cb3cf588&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
