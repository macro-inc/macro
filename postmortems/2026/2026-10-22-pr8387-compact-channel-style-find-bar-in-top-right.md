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
source: enriched
---

# fix(spreadsheet): compact channel-style find bar in top-right

[#8387](https://github.com/macro-inc/macro/pull/8387), merged 2026-10-22.

## Symptom

The spreadsheet find dialog covered the sheet, and Cmd/Ctrl+F could open browser find from certain controls.

## Root cause

The find UI was a centered modal, and formula or toolbar inputs could stop the shortcut before the editor handled it.

## Fix

`SpreadsheetDialogs.tsx` renders a compact floating find bar with optional replace controls. The spreadsheet catches the shortcut in the capture phase and prevents browser find.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-spreadsheet/components/SpreadsheetWorkbookDialogs.test.tsx` adds find-bar coverage. Desktop and mobile spreadsheet browser tests follow the new UI.

## Prior art

None found.
