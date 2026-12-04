---
pr: 2730
title: "fix(search): keep tab in search, hint @mention in placeholder"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: enriched
---

# fix(search): keep tab in search, hint @mention in placeholder

[#2730](https://github.com/macro-inc/macro/pull/2730), merged 2026-04-21.

## Symptom

Pressing Tab in the left Soup search field moved focus to the right pane's search field.

## Root cause

The wrapper's keydown handler never received the event because `MarkdownShell.tsx` stops propagation inside the editor.

## Fix

Register an `onTab` handler on the Lexical builder in `soup-view-search-bar.tsx` so it can prevent the default focus move. Extend the placeholder to advertise the existing contact mention filter.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
