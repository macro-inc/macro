---
pr: 10823
title: "fix(database-query): translate the database answer card"
date: 2026-11-14
area: "database-query"
crates:
  - "web"
paths:
  - "apps/web/src/features/database-query/components/answer-skeleton.tsx"
  - "apps/web/src/features/database-query/components/answer-title-field.tsx"
  - "apps/web/src/features/database-query/components/answer-value.tsx"
  - "apps/web/src/features/database-query/components/plot-chart.tsx"
  - "apps/web/src/features/database-query/components/query-chart.tsx"
  - "apps/web/src/features/database-query/components/query-results.tsx"
  - "apps/web/src/features/database-query/components/question-details.tsx"
  - "apps/web/src/features/database-query/components/resizable-answer.tsx"
  - "apps/web/src/features/database-query/core/answer-cell.test.ts"
  - "apps/web/src/features/database-query/core/answer-cell.ts"
  - "apps/web/src/features/database-query/core/answer-format.ts"
  - "apps/web/src/features/database-query/core/query-chart-plot.ts"
  - "apps/web/src/features/database-query/core/query-chart.ts"
  - "apps/web/src/features/database-query/core/query.ts"
  - "apps/web/src/features/database-query/views/live-question.tsx"
  - "apps/web/src/lib/i18n/index.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/database-answers.ts"
severity: user-facing
source: enriched
---

# fix(database-query): translate the database answer card

[#10823](https://github.com/macro-inc/macro/pull/10823), merged 2026-11-14.

## Symptom

The database answer card continued to display hard-coded English in its loading and result states.

## Root cause

Components including `answer-skeleton.tsx` and `answer-title-field.tsx` embedded UI labels directly.

## Fix

Move card strings into the `databaseAnswers` i18n namespace and use translation keys throughout the card. Share the Details key between loading and loaded states.

## How it was found

_not recorded_

## Prevention

Update cell label coverage in `features/database-query/core/answer-cell.test.ts`.

## Prior art

- [#10731](https://github.com/macro-inc/macro/pull/10731): Introduced the loading card whose labels are localized here.
