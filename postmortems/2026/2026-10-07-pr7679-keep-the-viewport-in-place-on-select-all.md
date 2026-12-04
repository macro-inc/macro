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
source: backfilled
---

# fix(sheets): keep the viewport in place on select all

[#7679](https://github.com/macro-inc/macro/pull/7679), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Cmd/Ctrl+A in a sheet selected every cell but then scrolled to the bottom-right corner, where there is usually nothing. The grid's keydown wrapper scrolls the selection focus into view whenever it changes, and select all puts the focus on the last cell. The grid now skips that reveal for select all, so the selection covers the whole sheet and the viewport stays where it was. The menu "Select all" command never revealed the selection, so it already behaved this way.

## How it was found

_not recorded_

## Prevention

- `SpreadsheetGrid.test.tsx`: new unit test checks that Cmd+A selects `A1:Z200` without scrolling the last cell into view. It fails without the fix.
- `editor-interactions.browser.e2e.ts`: new Playwright test scrolls the grid, presses Cmd/Ctrl+A, and checks that `scrollTop`/`scrollLeft` don't change. It fails without the fix. The rest of the suite passes.
- All 712 `block-spreadsheet` vitest tests pass, and `just check` passes.

Before (jumps to rows 164–200, columns M–Z):
[Before fix](https://cursor.com/agents/bc-c30053a9-3350-4a9e-ad59-e3cbf3bb286d/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fselect-all-before-fix.png)

After (viewport unchanged, `A1:Z200` selected):
[After fix](https://cursor.com/agents/bc-c30053a9-3350-4a9e-ad59-e3cbf3bb286d/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fselect-all-after-fix.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-c30053a9-3350-4a9e-ad59-e3cbf3bb286d?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c30053a9-3350-4a9e-ad59-e3cbf3bb286d&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
