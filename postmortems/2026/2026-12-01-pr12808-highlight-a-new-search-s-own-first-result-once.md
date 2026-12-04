---
pr: 12808
title: "fix(search): highlight a new search's own first result once its rows land"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): highlight a new search's own first result once its rows land

[#12808](https://github.com/macro-inc/macro/pull/12808), merged 2026-12-01.

## Symptom

A new desktop search without Best Matches could keep the old result highlighted and open it on Enter.

## Root cause

The selection reset ran while prior rows were shown, and swapping in new rows did not trigger the Best Matches regroup logic.

## Fix

In `first-row-focus.ts`, follow the first settled row for the new search while the list still holds the automatically placed selection. Preserve a row the user selected manually.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts` covers settled results and preserving keyboard selection.

## Prior art

- [#12750](https://github.com/macro-inc/macro/pull/12750): It introduced the first-row focus rule extended here.
