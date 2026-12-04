---
pr: 4633
title: "fix(search): format document names in server search results"
date: 2026-07-08
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix(search): format document names in server search results

[#4633](https://github.com/macro-inc/macro/pull/4633), merged 2026-07-08.

## Symptom

The same file could appear with its extension in local results and without it in server search results.

## Root cause

`useSearchResponseItemMapper` used raw indexed document names and name highlights while local entries used `formatDocumentName`.

## Fix

`js/app/packages/queries/soup/transform-utils.ts` applies fully qualified document name formatting to both the server result name and its highlight. Unknown and code-style block types get the same extension suffix as in local results.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
