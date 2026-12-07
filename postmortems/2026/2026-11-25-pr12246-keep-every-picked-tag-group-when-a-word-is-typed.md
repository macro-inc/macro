---
pr: 12246
title: "fix(search): keep every picked tag group when a word is typed beside them"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
severity: user-facing
source: enriched
---

# fix(search): keep every picked tag group when a word is typed beside them

[#12246](https://github.com/macro-inc/macro/pull/12246), merged 2026-11-25.

## Symptom

Text search could return items missing a required tag when the picked tags included both an OR group and another required group.

## Root cause

`searchQueryParts` put bound tags into an ID filter that can represent only one group.

## Fix

`search-operators.ts` leaves complex tag groups in the search text for the service to parse by name. Simple bound groups continue to use IDs.

## How it was found

_not recorded_

## Prevention

`search-operators.test.ts` covers tags that cannot fit into a single ID filter group.

## Prior art

None found.
