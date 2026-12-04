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
source: backfilled
---

# fix(database-query): translate the database answer card

[#10823](https://github.com/macro-inc/macro/pull/10823), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

The loading card from #10731 hard-coded "Details" and its "Loading answer" status label, and the rest of the answer card was hard-coded English too. The i18n rule translates a surface whole or not at all, so the whole card moves to `t()`.

## Fix

- A new `databaseAnswers` locale namespace (English only) holds every message the answer card shows:
  - card chrome: title fallback, Details, close, rename hint, resize handle, the title field;
  - loading and error states, and the inline chip's value;
  - record counts, "Showing 100 of N", the empty and partial-answer notes, "View data";
  - cell labels: True/False, Empty, Unknown option, and reference counts as plurals ("2 documents");
  - chart messages: validation errors, the default title, "Other" and its tip, omitted rows, the load failure;
  - the reader's Details popover: question fallback, "Finding your answer…", "View SQL", Refresh.
- The loading card and the live card read the same `details` key, so the label doesn't switch language when the answer loads.
- The card's dates, times, time ranges, numbers and chart ticks are written for the interface locale with `formatLocale()` (`core/answer-format.ts`), as the i18n rule asks for a translated surface. The grid's shared formatters are unchanged, and English output is the same; a test checks a date and a number in German.
- `PluralKey` is now exported from `@app/lib/i18n` for the reference counts.
- Other languages show English until the periodic translation update fills them in.

Not in scope: the query editor and source picker popover. The messages it shares with the card, query errors (`core/query.ts`) and chart type names (`chartModeLabel`), stay untranslated with the editor.

A second review comment on #10731 suggested reserving the loading card's height when a read fails. It is answered on that thread and not changed here: a failed read is rare, and holding the card at the skeleton's height around a one-line error would leave a large blank area for as long as the error shows. A loading card and its loaded answer still match.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database-query/core/answer-cell.test.ts`

## Prior art

_not recorded_
