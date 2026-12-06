---
pr: 2739
title: "fix(search): only hint @mention in sidebar search placeholder"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: enriched
---

# fix(search): only hint @mention in sidebar search placeholder

[#2739](https://github.com/macro-inc/macro/pull/2739), merged 2026-04-21.

## Symptom

The contact-mention hint appeared in search inputs across list views.

## Root cause

In `soup-view-search-bar.tsx`, `SoupSearchbar` hardcoded the hint as its placeholder for all callers.

## Fix

Add an optional placeholder and default to “Search.” Pass the contact-mention hint only from the sidebar search view branch in `soup-filters-bar.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2730](https://github.com/macro-inc/macro/pull/2730): Introduced the contact-mention hint in the shared search bar placeholder.
