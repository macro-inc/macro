---
pr: 1570
title: "fix: mobile search bar"
date: 2026-02-18
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
severity: user-facing
source: enriched
---

# fix: mobile search bar

[#1570](https://github.com/macro-inc/macro/pull/1570), merged 2026-02-18.

## Symptom

On mobile, the Soup search bar could collapse to zero width and its contents could overlap the Inbox button.

## Root cause

`SearchBar` in `js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx` used `grow min-w-0` in a scrolling flex row and allowed the item to shrink.

## Fix

The outer search bar adds `shrink-0`. Its contents retain space when the toolbar scrolls horizontally.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
