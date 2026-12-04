---
pr: 10618
title: "fix(database): keep wrapped and multi-line text cell edits in their row"
date: 2026-11-13
area: "database"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/cell-text-editor/CellMentionEditor.tsx"
  - "apps/web/src/components/cell-text-editor/cell-mention-dom.test.ts"
  - "apps/web/src/components/cell-text-editor/cell-mention-dom.ts"
  - "apps/web/src/components/cell-text-editor/types.ts"
  - "apps/web/src/features/block-database/browser-test/multiline.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/rapid.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/records.tsx"
  - "apps/web/src/features/block-database/database-mentions.tsx"
  - "apps/web/src/features/crm/browser-test/editor.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/editor.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: backfilled
---

# fix(database): keep wrapped and multi-line text cell edits in their row

[#10618](https://github.com/macro-inc/macro/pull/10618), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Text cells with a long or multi-line value misbehaved while being edited, in Pipeline tables and in plain databases alike (MACRO-01a1cb96-25b5-7ac1-a815-b4ce3823d21c):

- Shift+Enter in an open text cell saved it and opened the cell in the row above, so the next line typed replaced that record's value.
- After a new line at the end of a value the caret stayed on the line above, so the next text typed landed before the line break.
- ArrowDown/ArrowUp left a wrapped note from whatever line the caret was on: only typed line breaks counted as lines, so a long single-paragraph note couldn't be moved through.
- A closed cell showed only the first line of a multi-line value.
- The editor drew the value at weight 400 and a 20.8px line, the closed cell at 500 and 20px: opening re-wrapped the lines and closing made the text turn bolder for a moment.

The original break, a wrapping cell opening over the rows below it, was already fixed on main by https://github.com/macro-inc/macro/pull/9650; its test still passes.

Recordings of main and this branch in both tables, and which test catches each fix: https://claude.ai/artifact/5o4oFE9FeDhT6xjPaCSSRs

## Fix

- `CellMentionEditor` takes `lineBreakOnShiftEnter`; the database grid's text editor sets it, so Shift+Enter starts a new line there, as Alt+Enter does. Ctrl/Cmd+Shift+Enter still reach the grid. Other cells keep Shift+Enter for moving up (https://github.com/macro-inc/macro/pull/8153), and spreadsheets, which share the editor, are unchanged.
- `cell-mention-dom`: a value ending in a newline is closed with a `<br>`, so its empty last line takes the caret, and a `<br>` that ends the editor is read as layout, not text. Chrome adds and drops its own as people type, which would otherwise save a stray newline.
- `caretOnEdgeLine` (grid cell) finds the caret's visual line from the text beside it, since the caret's own box can't place it at the start of a wrapped line or next to a pill, and lets an arrow leave the cell only when no text lies past that line.
- The text editor uses the closed cell's `font-medium` and `leading-5`.
- `DatabaseTextValue` joins a multi-line value's lines with spaces before single-line markdown, which renders only the first line. Markdown block markers at the start of a later line (`- `, `# `) then show as typed; before, those lines didn't show at all.
- Browser tests in the Pipeline fixture (`crm/browser-test/editor`) and a new plain-database fixture mode (`block-database/browser-test/records.html?multiline`), plus a unit test for the closing `<br>`. All fail on main. `rapid.browser.e2e.ts` now moves up with ArrowUp instead of Shift+Enter.
- The existing wrapping-cell layout test (`crm/browser-test/editor`) waits for the grid to move the rows below a grown cell. It read them before the grid's resize observer ran and failed about one run in five, on main too.
- Docs: `docs/agent-guide/databases.md` and `apps/web/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/cell-text-editor/cell-mention-dom.test.ts`
- `apps/web/src/features/block-database/browser-test/multiline.browser.e2e.ts`
- `apps/web/src/features/block-database/browser-test/rapid.browser.e2e.ts`
- `apps/web/src/features/block-database/browser-test/records.tsx`
- `apps/web/src/features/crm/browser-test/editor.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/editor.tsx`

## Prior art

_not recorded_
