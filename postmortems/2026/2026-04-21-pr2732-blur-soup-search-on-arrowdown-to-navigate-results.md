---
pr: 2732
title: "fix(search): blur soup search on ArrowDown to navigate results"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: enriched
---

# fix(search): blur soup search on ArrowDown to navigate results

[#2732](https://github.com/macro-inc/macro/pull/2732), merged 2026-04-21.

## Symptom

ArrowDown in the Soup search input did not move focus toward the results.

## Root cause

`MarkdownShell` stopped keydown propagation before the wrapper handler in `SoupSearchbar` could receive it.

## Fix

`soup-view-search-bar.tsx` handles `KEY_ARROW_DOWN_COMMAND` in Lexical and blurs the editor when the mention menu is closed. The open menu still handles the key itself.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2730](https://github.com/macro-inc/macro/pull/2730): used a Lexical command for Tab handling in the same search input.
