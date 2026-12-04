---
pr: 7682
title: "fix(sheets): show formula help only while typing and make it compact"
date: 2026-10-07
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/browser-test/editor-interactions.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/FormulaInput.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/FormulaInput.tsx"
  - "apps/web/src/features/block-spreadsheet/core/formula-completion.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/formula-completion.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(sheets): show formula help only while typing and make it compact

[#7682](https://github.com/macro-inc/macro/pull/7682), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Addresses the Sheets feedback that the formula suggestion popup appears when the user isn't typing a function and clogs the screen, especially after switching sheet tabs mid-formula.

**When help shows**
- A bare `=` no longer opens a 40-function list; the list appears only for a partial function name (`=SU`).
- Help opens only after an input event. Focusing, clicking or moving the caret in an existing formula, the formula bar remounting after a sheet-tab switch, and pointer-picked references leave it closed.
- A pointer press outside the editor/popup (cells, sheet tabs, toolbar) closes it; Escape closes it. Either keeps it closed until the next keystroke.
- When the cell editor swaps from the mention editor to the formula textarea (text starts with `=`), the swap counts as typing so help still follows.

**Smaller popup (closer to Google Sheets)**
- Width 384px → 288px, tighter rows, shorter list.
- List mode: rows plus a one-line signature of the highlighted function; removed the duplicated description, the example, and the key-hint footer.
- Argument mode: signature with the active argument highlighted plus a one-line argument description; no example.

Updated `docs/AGENT_GUIDE/documents.md` to match.

## How it was found

_not recorded_

## Prevention

- `vitest` for `src/features/block-spreadsheet`: 61 files, 712 tests pass. New tests cover typing-only opening, outside-press and Escape dismissal, and no list on a bare `=`.
- Playwright desktop fixture (`spreadsheet.browser`, `editor-interactions`): 29/29 pass. The cross-sheet reference test now also asserts help is visible while typing `=SUM(` and absent after switching tabs.
- Playwright mobile `android-chrome`: 7/7 pass. `iphone-webkit` could not launch in the cloud VM because of missing host libraries.
- Full desktop suite: 47/49. `chart-types` (Insert menu click timeout) and `collaboration` (needs a built sync worker) fail identically on the base branch.
- `just check` passes. `tsc --noEmit` is clean; it needed `--max-old-space-size=7000` to avoid running out of memory in the VM.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-994d57f3-7c56-48bf-8c46-d8f2da0f5dc9?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-994d57f3-7c56-48bf-8c46-d8f2da0f5dc9&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
