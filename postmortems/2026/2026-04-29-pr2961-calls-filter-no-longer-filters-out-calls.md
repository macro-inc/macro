---
pr: 2961
title: "fix(search): calls filter no longer filters out calls"
date: 2026-04-29
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(search): calls filter no longer filters out calls

[#2961](https://github.com/macro-inc/macro/pull/2961), merged 2026-04-29.

## Symptom

Selecting Calls in search filtered out call results. The email importance filter also failed.

## Root cause

In `search-filter-controls.tsx`, the Calls preset compiled a nil channel-ID exclusion into a call filter. The email preset also carried a nil thread-ID exclusion.

## Fix

Use `skipTargets: ['callf']` for the Calls preset and remove the email thread-ID exclusion. Bump the persisted view state version in `soup-view.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
