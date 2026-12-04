---
pr: 2730
title: "fix(search): keep tab in search, hint @mention in placeholder"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: backfilled
---

# fix(search): keep tab in search, hint @mention in placeholder

[#2730](https://github.com/macro-inc/macro/pull/2730), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Tab in the soup search bar was moving focus from the left pane's search to the right pane's search. Hooking `onTab` via the Lexical builder so `preventDefault` actually lands — the wrapping `onKeyDown` never received the event because `MarkdownShell.tsx:182` calls `stopPropagation` on keydown.
- Extend the placeholder from `"Search"` to `"Search, @mention contacts"` to surface the existing `@` mention filter.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
