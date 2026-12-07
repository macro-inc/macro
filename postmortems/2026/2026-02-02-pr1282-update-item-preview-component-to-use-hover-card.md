---
pr: 1282
title: "fix: update item preview component to use hover card core"
date: 2026-02-02
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/HoverCard.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
severity: user-facing
source: enriched
---

# fix: update item preview component to use hover card core

[#1282](https://github.com/macro-inc/macro/pull/1282), merged 2026-02-02.

## Symptom

_not recorded_

## Root cause

`ItemPreview.tsx` managed preview visibility with its own signal and debounced hover handlers.

## Fix

The preview now delegates opening and closing to the shared `HoverCard` component. `HoverCard.tsx` accepts a placement prop so the preview can position the card.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
