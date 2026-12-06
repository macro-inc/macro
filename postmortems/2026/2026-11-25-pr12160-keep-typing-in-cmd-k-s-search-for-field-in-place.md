---
pr: 12160
title: "fix(search): keep typing in Cmd+K's Search for field in place"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facets.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/views/search-draft.tsx"
severity: user-facing
source: enriched
---

# fix(search): keep typing in Cmd+K's Search for field in place

[#12160](https://github.com/macro-inc/macro/pull/12160), merged 2026-11-25.

## Symptom

Typing into Search for in Cmd+K could put each new character at the start of the field when a sender could not be resolved.

## Root cause

`SearchDraft` rebuilt facets on text changes. The From facet tried to resolve an unmatched name as an ID, and its query could suspend and remount the composer.

## Fix

`search-facets.tsx` only looks up stable sender IDs. `search-draft.tsx` memoizes the filters separately from the query text so typing leaves the facets in place.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts` verifies typing at the caret with an unresolved sender.

## Prior art

None found.
