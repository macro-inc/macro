---
pr: 1516
title: "fix: search not returning filtered responses"
date: 2026-02-16
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix: search not returning filtered responses

[#1516](https://github.com/macro-inc/macro/pull/1516), merged 2026-02-16.

## Symptom

Soup search returned results that did not reflect the selected filters.

## Root cause

The filter dispatch in `soup-view-context.tsx` omitted active filter IDs and built the include list without an exhaustive match.

## Fix

`SoupViewContextProvider` builds a typed `UnifiedSearchRequest` with the filters and include indexes. The active `FilterID` match handles document, file, task, and channel options and is exhaustive.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1494](https://github.com/macro-inc/macro/pull/1494): Addressed persistence of Soup query filters across navigation.
