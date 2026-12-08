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
source: enriched
---

# fix(database-query): open links and documents in query block tables

[#10713](https://github.com/macro-inc/macro/pull/10713), merged 2026-11-13.

## Symptom

URL and document cells in saved query results were rendered as text and could not be opened.

## Root cause

The answer cell model did not carry URL column provenance, and the display adapter lacked document navigation.

## Fix

Mark URL-derived values with `AnswerSource.link` and render them through `DatabaseLinkValue`. Reuse database document navigation for document mentions and row navigation for named relation results.

## How it was found

_not recorded_

## Prevention

Add result coverage in `answer-display.test.tsx`, `query-results.test.tsx`, `answer-cell.test.ts`, and `lib/core/database-sql/answer.test.ts`.

## Prior art

None found.
