---
pr: 5359
title: "fix(preview): resurrect preview on history navigation"
date: 2026-08-25
area: "preview"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(preview): resurrect preview on history navigation

[#5359](https://github.com/macro-inc/macro/pull/5359), merged 2026-08-25.

## Symptom

Going back or forward to a Soup view configured to open in preview mode could restore it without its preview split.

## Root cause

The controller navigation dissolved its preview pair, but the initial engagement effect in `soup-view.tsx` skipped history navigation.

## Fix

The effect now uses the preview preference independently of navigation cause. A restored controller can form its preview pair again, while the viewer itself is still skipped.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5172](https://github.com/macro-inc/macro/pull/5172): Preserved the same Inbox preview preference across empty results.
