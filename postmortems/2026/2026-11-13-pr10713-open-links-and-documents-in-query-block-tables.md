---
pr: 10713
title: "fix(database-query): open links and documents in query block tables"
date: 2026-11-13
area: "database-query"
crates:
  - "web"
paths:
  - "apps/web/src/features/database-query/answer-display.test.tsx"
  - "apps/web/src/features/database-query/answer-display.tsx"
  - "apps/web/src/features/database-query/components/answer-value.tsx"
  - "apps/web/src/features/database-query/components/query-results.test.tsx"
  - "apps/web/src/features/database-query/context/answer-display.tsx"
  - "apps/web/src/features/database-query/core/answer-cell.test.ts"
  - "apps/web/src/features/database-query/core/answer-cell.ts"
  - "apps/web/src/features/database-query/core/query-chart.test.ts"
  - "apps/web/src/features/database-query/core/tool-answer.test.ts"
  - "apps/web/src/features/database-query/core/tool-answer.ts"
  - "apps/web/src/features/database-query/tests/plain-answer-display.tsx"
  - "apps/web/src/lib/core/database-sql/answer.test.ts"
  - "apps/web/src/lib/core/database-sql/answer.ts"
severity: user-facing
source: backfilled
---

# fix(database-query): open links and documents in query block tables

[#10713](https://github.com/macro-inc/macro/pull/10713), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A saved query shown as a table in a document drew a URL column's address as plain text, and a document column as a label with nothing to click. The same cells open from the database grid.

## Fix

- Answers record that a result column was read from a URL column (`AnswerSource.link`), and those values draw with the grid's `DatabaseLinkValue`: http, https and mailto addresses become links that open in a new tab; anything else (for example `javascript:`) stays text.
- Document mentions open the document through the grid's `createDatabaseDocumentNavigation`.
- A relation's named rows open their row, like a `row_id` cell already did.
- Every query block view draws cells through `ResultValue`, so tables, single values and a chart's data table all change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database-query/answer-display.test.tsx`
- `apps/web/src/features/database-query/components/query-results.test.tsx`
- `apps/web/src/features/database-query/core/answer-cell.test.ts`
- `apps/web/src/features/database-query/core/query-chart.test.ts`
- `apps/web/src/features/database-query/core/tool-answer.test.ts`
- `apps/web/src/features/database-query/tests/plain-answer-display.tsx`
- `apps/web/src/lib/core/database-sql/answer.test.ts`

## Prior art

_not recorded_
