---
pr: 4043
title: "fix(soup): empty state showing while switching views"
date: 2026-06-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): empty state showing while switching views

[#4043](https://github.com/macro-inc/macro/pull/4043), merged 2026-06-12.

## Symptom

Switching entity-list views could briefly display the empty state while results were still fetching.

## Root cause

`SoupViewList` used `isLoading` for the loading branch and allowed empty rows alone to trigger the empty branch.

## Fix

`soup-view.tsx` displays the loading state while fetching with no rows. The ordinary empty state requires fetching to finish.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
