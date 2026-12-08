---
pr: 1970
title: "fix(search): highlight sender names derived from email local part"
date: 2026-03-16
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix(search): highlight sender names derived from email local part

[#1970](https://github.com/macro-inc/macro/pull/1970), merged 2026-03-16.

## Symptom

A search match on an email sender could leave the displayed sender unhighlighted when the display used the address's local part.

## Root cause

`getSearchData` used the API's sender highlight text, which could contain a display name instead of the matched query term.

## Fix

`useSearchResponseItemMapper` passes the query to `getSearchData` in `transform-utils.ts`. When a sender match exists, it adds the lowercased query words to the highlight terms without duplicating them.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
