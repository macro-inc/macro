---
pr: 3354
title: "fix(soup): keep search bar focusable when editor collapses to 0 height"
date: 2026-05-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: enriched
---

# fix(soup): keep search bar focusable when editor collapses to 0 height

[#3354](https://github.com/macro-inc/macro/pull/3354), merged 2026-05-18.

## Symptom

An empty-looking entity-list search box could stop receiving focus from clicks.

## Root cause

Lexical could leave a paragraph containing a whitespace span. The `.md-p:empty` rule did not match it, allowing the editable hit area to collapse.

## Fix

`soup-view-search-bar.tsx` gives the contenteditable a minimum height of one line (`1lh`). The search field retains a clickable area when the paragraph collapses.

## How it was found

The PR body records inspecting a stuck editor that contained a whitespace span.

## Prevention

No new regression test added.

## Prior art

None found.
