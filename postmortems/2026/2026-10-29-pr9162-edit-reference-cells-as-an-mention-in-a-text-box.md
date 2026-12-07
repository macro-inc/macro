---
pr: 9162
title: "fix(database): edit reference cells as an @ mention in a text box"
date: 2026-10-29
area: "database"
crates:
  - "web"
paths:
  - "apps/web/src/features/database/components/grid-cell.preview.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
severity: user-facing
source: enriched
---

# fix(database): edit reference cells as an @ mention in a text box

[#9162](https://github.com/macro-inc/macro/pull/9162), merged 2026-10-29.

## Symptom

Clicking a reference cell opened its mention picker over an invisible input without a visible caret.

## Root cause

`grid-cell.tsx` removed the leading `@` from the draft and hid the caret while the reference picker was open.

## Fix

`GridCell` seeds the editable draft with `@`, makes the caret visible, and hides the displayed value during editing. Escape restores the existing reference without writing.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/database/components/grid-cell.preview.test.tsx` checks the initial `@` and keeps coverage for preview identity through search and cancellation.

## Prior art

- [#7774](https://github.com/macro-inc/macro/pull/7774): Kept the mounted preview stable while changing reference editing.
