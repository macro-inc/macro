---
pr: 8387
title: "fix(spreadsheet): compact channel-style find bar in top-right"
date: 2026-10-22
area: "spreadsheet"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.mobile.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetDialogs.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetWorkbookDialogs.test.tsx"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(spreadsheet): compact channel-style find bar in top-right

[#8387](https://github.com/macro-inc/macro/pull/8387), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The spreadsheet find/replace dialog was a large centered modal that blocked the sheet. Search should stay out of the way like channel find, and only grow when the user needs replace. Cmd/Ctrl+F must open the sheet find bar and never the browser find dialog.

## Fix

Desktop and mobile use a floating find bar in the top-right (`absolute top-2 right-3`), matching channel find layout and styling. By default it is compact: magnifying glass, query, match count, prev/next, optional replace toggle, and close. Expanding replace reveals the replacement field, Replace / All actions, and match options (case, entire cell, formulas).

Cmd/Ctrl+F is handled in the capture phase on the spreadsheet editor so formula-bar and toolbar inputs that `stopPropagation` cannot fall through to the browser. The find bar itself also `preventDefault`s the shortcut and re-selects the query.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.browser.e2e.ts`
- `apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.mobile.e2e.ts`
- `apps/web/src/features/block-spreadsheet/components/SpreadsheetWorkbookDialogs.test.tsx`

## Prior art

_not recorded_
