---
pr: 3307
title: "fix(soup): group by option persisting across all tabs"
date: 2026-05-15
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
severity: user-facing
source: enriched
---

# fix(soup): group by option persisting across all tabs

[#3307](https://github.com/macro-inc/macro/pull/3307), merged 2026-05-15.

## Symptom

A Group By selection carried over when switching Soup tabs.

## Root cause

The tab-change path in `soup-view-tabs.tsx` left the active group ID in shared Soup state.

## Fix

The tab handler now calls `soup.grouping.setActiveGroupId(undefined)`. The previous tab's grouping is cleared on switch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
