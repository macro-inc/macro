---
pr: 13310
title: "fix(search): open Search's suggestions with no row highlighted"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): open Search's suggestions with no row highlighted

[#13310](https://github.com/macro-inc/macro/pull/13310), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Search field kept its highlighted suggestion row keyed by the field's text, so after a pick, typing the same text again (or leaving the field and coming back) brought the old row back highlighted and Enter or Tab took it; this hit every operator's rows, people included. The highlight now belongs to the edit it was made in and clears when focus arrives or leaves, as Mail's search field does, so rows open with nothing highlighted until an arrow moves.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx`

## Prior art

_not recorded_
