---
pr: 3297
title: "fix(soup): poor ui styling for group by load more and group headers"
date: 2026-05-15
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): poor ui styling for group by load more and group headers

[#3297](https://github.com/macro-inc/macro/pull/3297), merged 2026-05-15.

## Symptom

Soup's grouped list had inconsistent group-header and load-more styling.

## Root cause

_not recorded_

## Fix

`soup-view.tsx` updates the group header and grouped load-more controls, including the surface and focus treatment of `DefaultGroupHeader`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
