---
pr: 9650
title: "fix(databases): paint grid rows opaque over the row lines"
date: 2026-11-05
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/editor.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/editor.tsx"
  - "apps/web/src/features/database/components/database-table.tsx"
severity: user-facing
source: backfilled
---

# fix(databases): paint grid rows opaque over the row lines

[#9650](https://github.com/macro-inc/macro/pull/9650), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Opening a text cell whose value wraps in a pipeline table made the grid look broken: horizontal lines cut through the open row and struck through the text of every row below it.

The virtualized `DatabaseTable` draws its row lines as one background layer under the rows, repeated at the estimated row height. Rows were transparent, so a row that grew past that height, such as an open wrapping text cell, showed the lines through itself, and the lines stayed offset in every row below it. The opaque sticky `#` column hid them in that column only. A regular database view at a single-line height never shows the mismatch, which is why it looked specific to pipelines.

## Fix

Each row now paints the panel surface and layers its hover and highlight tints on top as gradients, so nothing drawn under a row shows through. Cell selection and presence tints still sit on top of the row unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/editor.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/editor.tsx`

## Prior art

_not recorded_
