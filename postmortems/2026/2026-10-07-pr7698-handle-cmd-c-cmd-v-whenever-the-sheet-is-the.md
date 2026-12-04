---
pr: 7698
title: "fix(sheets): handle Cmd+C / Cmd+V whenever the sheet is the active block"
date: 2026-10-07
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/SpreadsheetBlock.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "apps/web/src/features/block-spreadsheet/core/clipboard-scope.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/clipboard-scope.ts"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
severity: user-facing
source: backfilled
---

# fix(sheets): handle Cmd+C / Cmd+V whenever the sheet is the active block

[#7698](https://github.com/macro-inc/macro/pull/7698), merged 2026-10-07.

## Symptom

Copy, cut, and paste in a spreadsheet only worked after clicking into the grid. Before, the clipboard handlers were attached only to the grid element (`role="grid"`). When focus sat anywhere else in the sheet's view, the shortcut did nothing: the toolbar, the header/title bar, the footer, the Drive preview container, or `body` after focus was dropped.

## Root cause

_not recorded_

## Fix

- `SpreadsheetGrid`'s copy, cut, and paste logic is now in shared functions. A document-level listener calls them for clipboard events that fire outside the grid, but only when **all** of these hold:
  - no other handler has already handled the event,
  - no cell is being edited,
  - the target is not an input, textarea, or contenteditable,
  - the target is not inside a dialog, menu, or listbox,
  - for copy and cut, no text is selected outside the grid,
  - the block confirms the event belongs to the sheet (`ownsClipboard`).
- The listener also cancels `beforecopy`, `beforecut`, and `beforepaste`. Without that, WebKit (Safari and the desktop WKWebView) won't dispatch clipboard events when focus is on something that isn't editable.
- `SpreadsheetBlock` decides ownership with the new `clipboardTargetInScope` helper. The sheet's split panel must be active. The event target must then be one of these:
  - the sheet's block element,
  - the header/toolbar slots the sheet renders into,
  - a wrapper around the block that isn't itself inside another block (such as the focused Drive `PreviewPanel` root),
  - the split panel, when the sheet is its main content,
  - `body`.
- Drive renders sheets in an inline preview, so the panel-wide rule is skipped there; that keeps focus in the Drive sidebar or list from pasting into the sheet. A host block such as a canvas keeps control of its own clipboard.

## How it was found

_not recorded_

## Prevention

- New unit tests:
  - `SpreadsheetGrid.test.tsx`: copy, `beforecopy`, and paste from a focused button outside the grid; foreign targets ignored; in-grid copy unchanged; outside inputs and text selections left native.
  - `clipboard-scope.test.ts`: the block, chrome, wrapper, body, and panel cases, plus the canvas-host exclusion.
- `bunx vitest run src/features/block-spreadsheet`: 716 tests pass. `tsc` and `just check` pass.
- Real app (local stack, headless Chrome via Playwright, sheet open in Drive):
  - Select A1:A2, click empty header space (focus is now the preview `div`, not the grid), Ctrl+C, select C1, click the header again, Ctrl+V. C1 and C2 fill in.
  - Focused toolbar Undo button: paste fills E1:E2.
  - Focused Drive sidebar button: nothing is pasted.
  - The "Go to cell" input keeps its native paste.

[Paste with focus outside the grid fills C1:C2](https://cursor.com/agents/bc-742ae0a5-bc98-4187-83c8-7a7095b863ea/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsheets-paste-outside-grid.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-742ae0a5-bc98-4187-83c8-7a7095b863ea?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-742ae0a5-bc98-4187-83c8-7a7095b863ea&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
