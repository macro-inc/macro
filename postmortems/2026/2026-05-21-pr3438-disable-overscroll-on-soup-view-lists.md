---
pr: 3438
title: "fix: disable overscroll on soup-view lists"
date: 2026-05-21
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix: disable overscroll on soup-view lists

[#3438](https://github.com/macro-inc/macro/pull/3438), merged 2026-05-21.

## Symptom

Clicks in the virtualized Soup list could wait for the overscroll bounce to finish.

## Root cause

The virtualizer in `SoupList` in `soup-view.tsx` allowed overscroll.

## Fix

`SoupList` adds `overscroll-none` to the virtualizer class. The bounce no longer delays clicking a row.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
