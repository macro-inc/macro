---
pr: 4089
title: "fix(search): restore per-view search bar text across navigation"
date: 2026-06-15
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/tests/e2e/local-search-state.spec.ts"
severity: user-facing
source: backfilled
---

# fix(search): restore per-view search bar text across navigation

[#4089](https://github.com/macro-inc/macro/pull/4089), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since the soup view provider was hoisted to the split panel (#3906/#3935), its search-text signal lives for the panel's lifetime, and `soup-view.tsx` restored `search.filters`/`search.predicates` from the history entry but seeded search text from props only — so each view reset to empty and back/forward no longer restored a view's own query. This reads `search.text` from the entry, mirroring filters/predicates, and adds local e2e coverage for opening a result and switching sidebar views.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/tests/e2e/local-search-state.spec.ts`

## Prior art

_not recorded_
