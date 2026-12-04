---
pr: 13096
title: "fix(search): offer the closest channel before the channel list has loaded"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/empty-states.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-reading.ts"
severity: user-facing
source: enriched
---

# fix(search): offer the closest channel before the channel list has loaded

[#13096](https://github.com/macro-inc/macro/pull/13096), merged 2026-12-02.

## Symptom

Search could show the no-channel message immediately and delay its Did you mean suggestion until all channel pages had loaded.

## Root cause

`createSearchEmptyReading` used only the paginated channel directory, although the operator lookup already fetched joined channel names.

## Fix

`search-empty-reading.ts` includes names from `joinedChannelNamesQueryOptions` while the directory loads. It shares the operator lookup's query key.

## How it was found

A development account showed the correction missing at seven seconds and present at 25 seconds on desktop and phone.

## Prevention

`apps/web/src/features/next-soup/soup-view/empty-states.test.tsx` checks that a joined channel can be suggested before directory paging finishes.

## Prior art

None found.
