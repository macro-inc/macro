---
pr: 8076
title: "fix(editor): keep date mentions in table cells"
date: 2026-10-15
area: "editor"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableCellContent.test.ts"
  - "packages/lexical-core/tests/tables.test.ts"
  - "packages/lexical-core/transformers/tables.ts"
severity: user-facing
source: enriched
---

# fix(editor): keep date mentions in table cells

[#8076](https://github.com/macro-inc/macro/pull/8076), merged 2026-10-15.

## Symptom

Date and time chips disappeared from table cells during markdown import or export.

## Root cause

The table-cell transformer lists in `packages/lexical-core/transformers/tables.ts` omitted `I_DATE_MENTION`.

## Fix

Add `I_DATE_MENTION` to table-cell conversion. Date mentions now round-trip through both internal tables and pipe tables.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/tables.test.ts` adds round-trip coverage and `tableCellContent.test.ts` checks a date mention appended to a cell.

## Prior art

None found.
