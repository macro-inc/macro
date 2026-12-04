---
pr: 1549
title: "fix: clear button not visible on hover unfocused state"
date: 2026-02-17
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
severity: user-facing
source: enriched
---

# fix: clear button not visible on hover unfocused state

[#1549](https://github.com/macro-inc/macro/pull/1549), merged 2026-02-17.

## Symptom

The Soup search clear button was hard to see while hovering an unfocused search field.

## Root cause

The clear icon in `soup-toolbar.tsx` changed to the accent text color on hover.

## Fix

Replace the hover color with an opacity modifier in `SearchBar`. The icon retains its base color on hover.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1495](https://github.com/macro-inc/macro/pull/1495): Earlier fix to the Soup search clear behavior.
