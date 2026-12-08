---
pr: 39
title: "fix(soup): clipped lineheight for certain items"
date: 2025-11-10
area: "soup"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix(soup): clipped lineheight for certain items

[#39](https://github.com/macro-inc/macro/pull/39), merged 2025-11-10.

## Symptom

Some Soup items showed a clipped message preview.

## Root cause

The single-line `StaticMarkdown` wrapper in `EntityWithEverything.tsx` used `leading-none` with no vertical padding.

## Fix

`EntityWithEverything.tsx` adds `py-1` to the preview wrapper. This gives the text vertical room inside the single-line clamp.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
