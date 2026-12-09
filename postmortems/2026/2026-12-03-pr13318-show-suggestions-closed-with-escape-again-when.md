---
pr: 13318
title: "fix(search): show suggestions closed with Escape again when the same text is typed"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): show suggestions closed with Escape again when the same text is typed

[#13318](https://github.com/macro-inc/macro/pull/13318), merged 2026-12-03.

## Symptom

Search suggestions dismissed with Escape could remain hidden after clearing the input and entering the same text again.

## Root cause

`SearchbarInput` keyed the dismissal to text, which made a later edit with identical text look like the dismissed edit.

## Fix

`soup-view-search-bar.tsx` stores dismissal against the current `FieldEdit` object. Retyping creates a new edit, while focus returning without an edit retains the dismissal.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx` covers dismissal and retyping.

## Prior art

- [#12669](https://github.com/macro-inc/macro/pull/12669): addressed Escape dismissal during focus handoff in the shared field.
