---
pr: 3435
title: "fix(soup): search not working while group by is active"
date: 2026-05-21
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): search not working while group by is active

[#3435](https://github.com/macro-inc/macro/pull/3435), merged 2026-05-21.

## Symptom

Soup search did not show the expected results while Group by was active.

## Root cause

The grouped-row branch of `SoupViewContextProvider` continued to supply grouped items while search was running.

## Fix

`js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx` also checks `search.isSearching()` before returning grouped items. Active search uses the ungrouped path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
