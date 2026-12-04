---
pr: 13318
title: "fix(search): show suggestions closed with Escape again when the same text is typed"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): show suggestions closed with Escape again when the same text is typed

[#13318](https://github.com/macro-inc/macro/pull/13318), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Suggestion rows closed with Escape stayed closed when the field was cleared and the same text typed again, because the dismissal was keyed by the field's text; this is the field shared by the Search view, Command K's Search for and find in a channel. The dismissal now belongs to the edit it was made in, the per-edit object the highlighted row already uses (as in Mail's field), so any later edit shows the rows again, while focus leaving and coming back, which is no edit, still keeps them closed for a dialog that hands focus back to the field.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx`

## Prior art

_not recorded_
