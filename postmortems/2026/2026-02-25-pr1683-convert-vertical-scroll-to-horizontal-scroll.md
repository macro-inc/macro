---
pr: 1683
title: "fix(soup toolbar): convert vertical scroll to horizontal scroll"
date: 2026-02-25
area: "soup toolbar"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
severity: user-facing
source: enriched
---

# fix(soup toolbar): convert vertical scroll to horizontal scroll

[#1683](https://github.com/macro-inc/macro/pull/1683), merged 2026-02-25.

## Symptom

A vertical mouse-wheel gesture did not scroll the Soup toolbar horizontally.

## Root cause

`ScrollIndicators` in `soup-toolbar.tsx` listened for scroll events but did not map wheel input to horizontal scrolling.

## Fix

The toolbar uses the dominant wheel delta to update `scrollLeft` and refresh the clipping indicators. Cleanup removes the wheel and scroll listeners.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
