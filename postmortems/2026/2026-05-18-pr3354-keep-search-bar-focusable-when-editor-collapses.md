---
pr: 3354
title: "fix(soup): keep search bar focusable when editor collapses to 0 height"
date: 2026-05-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): keep search bar focusable when editor collapses to 0 height

[#3354](https://github.com/macro-inc/macro/pull/3354), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The `.md-p:empty` rule only matches truly empty paragraphs, so when Lexical leaves the soup search editor as `<p><span> </span></p>` (observed in a stuck state) the contenteditable collapses to 0 height and clicks miss it. Forces `min-height: 1.5em` on the contenteditable and `<p>` inside `data-soup-search` so the hit area never collapses.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
