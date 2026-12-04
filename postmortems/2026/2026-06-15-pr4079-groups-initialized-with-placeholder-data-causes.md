---
pr: 4079
title: "fix(soup): groups initialized with placeholder data causes incorrect items to show"
date: 2026-06-15
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): groups initialized with placeholder data causes incorrect items to show

[#4079](https://github.com/macro-inc/macro/pull/4079), merged 2026-06-15.

## Symptom

The list could initialize its group queries with stale placeholder groups.

## Root cause

In `soup-view-context.tsx`, `SoupViewContextProvider` read groups from `itemsQuery.data` without checking whether the response was placeholder data.

## Fix

Return early while `itemsQuery.isPlaceholderData` is true. Group initialization now waits for data from the active query.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
