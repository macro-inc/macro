---
pr: 4639
title: "fix(soup): preview panel visible too long on narrow split"
date: 2026-07-08
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/use-preview-pane-visibility.ts"
severity: user-facing
source: enriched
---

# fix(soup): preview panel visible too long on narrow split

[#4639](https://github.com/macro-inc/macro/pull/4639), merged 2026-07-08.

## Symptom

The soup preview pane stayed visible as a split became too narrow.

## Root cause

`use-preview-pane-visibility.ts` treated a split as wide at `512`.

## Fix

Raise `WIDE_SPLIT_PANEL_BREAKPOINT` from `512` to `640`. Closing down to a narrower split hides the preview sooner.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
