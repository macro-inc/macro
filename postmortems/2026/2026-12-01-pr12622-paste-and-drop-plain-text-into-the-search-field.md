---
pr: 12622
title: "fix(search): paste and drop plain text into the Search field"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-paste.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): paste and drop plain text into the Search field

[#12622](https://github.com/macro-inc/macro/pull/12622), merged 2026-12-01.

## Symptom

Formatted text pasted or dropped into Search could reach the backend as Markdown. Formatting shortcuts could also leave styles on subsequent input.

## Root cause

The shared Lexical search field accepted rich paste, drop, and formatting commands.

## Fix

Insert plain text or a link fallback on paste and drop in `soup-view-search-bar.tsx`. Normalize whitespace to one line and consume formatting commands so Find and Search for use the same plain input.

## How it was found

_not recorded_

## Prevention

`searchbar-input-paste.test.tsx` and `universal-input/browser-test/global-search.browser.e2e.ts` cover formatted paste and the query text.

## Prior art

None found.
