---
pr: 1124
title: "fix(database): guard against grid rows covering a taller row above them"
date: 2026-12-11
area: "database"
crates:
  - "web"
paths:
  - "apps/web/tests/ui/database/grid.tsx"
  - "apps/web/tests/ui/database/wrap.browser.e2e.ts"
  - "postmortems/2026/2026-12-11-pr1124-guard-against-grid-rows-covering-a-taller-row-above-them.md"
severity: user-facing
source: written
---

# fix(database): guard against grid rows covering a taller row above them

[#1124](https://github.com/macro-inc/macro-internal/pull/1124).

## Symptom

In a CRM pipeline table, some rows showed as blank bands with their name hidden and their chips cut off by the row below, other rows had large gaps between them, and clicking a blank band opened a record that was not shown there.

## Root cause

The shared grid (`database-table.tsx`) virtualizes rows with TanStack Virtual, which caches each row's measured height. On the first ResizeObserver measurement, the released code set the row height estimate to that size and queued a call to the virtualizer's `measure()` right after the batch. That clears every cached size, including the sizes the observer had just reported for the other mounted rows. The observer reports an element again only when its size changes, so a row taller than the first one (its multi-value pills wrapped onto more lines) kept the one-line estimate as its size. The next row was placed inside it and, being opaque and later in the DOM, covered its top. When the first row was the tall one, its height became the estimate for every row, so the plain rows below it were spaced apart.

## Fix

The code was already fixed on main by [#818](https://github.com/macro-inc/macro-internal/pull/818) (wrap text cells by default). It collects the first batch of measured sizes, sets the estimate from the smallest, and restores every other size from that batch after `measure()`. #818's tests cover rows made tall by wrapped text, where the wrap effect measures the mounted rows again after `measure()` and would hide a lost size. Rows made tall by multi-value pills, the reported case, depend on the first-batch restore alone. This PR adds a test for that case.

## How it was found

A user report with a screenshot of a pipeline view. It was reproduced in the database grid browser harness with the released table code and a multi-select column whose pills wrap on one row: the next row started 88 px inside it. A throwaway dev pipeline of the same shape (a wrapping multi-select column, two filters, three sorts) then drew its rows with no gaps on main, on desktop and on phone.

## Prevention

`apps/web/tests/ui/database/wrap.browser.e2e.ts` ("a row made tall by wrapping pills keeps the rows below clear") uses a harness Tags column (`?tags=1`) that makes one row tall with no text wrapping. It asserts that the next row starts at that row's bottom and that a tall first row leaves no gaps below it. It fails on the released table code. It is also the only test in the suite that fails when the restore loop is removed from main: #818's wrapped-text tests still pass then.

## Prior art

- [#9650](https://github.com/macro-inc/macro/pull/9650): painted grid rows opaque over the row lines. Opaque rows are why an undersized row is covered rather than overflowing visibly.
- [#8216](https://github.com/macro-inc/macro/pull/8216): made every cell clickable across the full row height. Tall wrapped rows are a known case in this grid, and code that assumes the one-line height breaks on them.
- [#5039](https://github.com/macro-inc/macro/pull/5039): a poor height estimate left gaps in a virtualized list (Virtua). Measured sizes must take over from the estimate and stay.
