---
pr: 1570
title: "fix: mobile search bar"
date: 2026-02-18
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
severity: user-facing
source: backfilled
---

# fix: mobile search bar

[#1570](https://github.com/macro-inc/macro/pull/1570), merged 2026-02-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The fix: Added shrink-0 to the SearchBar's outer div at soup-toolbar.tsx:539. The issue wa that grow min-w-0 (from commit 62b06ecad93) allowed the search bar to collapse to 0 width in the scrollable flex container on mobile, causing its content to overflow and overlap with the Inbox button. shrink-0 prevents the flex item from shrinking below its content size.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
