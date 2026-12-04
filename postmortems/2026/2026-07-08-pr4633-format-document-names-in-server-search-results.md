---
pr: 4633
title: "fix(search): format document names in server search results"
date: 2026-07-08
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: backfilled
---

# fix(search): format document names in server search results

[#4633](https://github.com/macro-inc/macro/pull/4633), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Server search result rows mapped `result.name` raw while local/history rows format names through `formatDocumentName`, so the same file rendered as "pdf copy" from the server and "pdf copy.zip" locally depending on which instance won the featured slot. Applies the same `fullyQualifiedBlockName` formatting in the search response mapper, so only unknown/code-style block types gain the extension suffix.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
