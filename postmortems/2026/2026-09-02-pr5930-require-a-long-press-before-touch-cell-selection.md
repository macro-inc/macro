---
pr: 5930
title: "fix(md-tables): require a long press before touch cell selection"
date: 2026-09-02
area: "md-tables"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tablePlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableTouchDragGuard.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableTouchSelection.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableTouchSelection.ts"
severity: user-facing
source: enriched
---

# fix(md-tables): require a long press before touch cell selection

[#5930](https://github.com/macro-inc/macro/pull/5930), merged 2026-09-02.

## Symptom

Scrolling past a Markdown table on a phone could select cells without a long press.

## Root cause

The Lexical table observer treated a touch drag with the primary button bit set as a cell-selection drag.

## Fix

`tablePlugin.ts` registers `tableTouchDragGuard.ts` to keep scrolling gestures out of the selection observer. `tableTouchSelection.ts` continues to handle deliberate long presses.

## How it was found

_not recorded_

## Prevention

`tableTouchSelection.test.ts` covers dragging before the long press and preserves the caret when scrolling past a table.

## Prior art

None found.
