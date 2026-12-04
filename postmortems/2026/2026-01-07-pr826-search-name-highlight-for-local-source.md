---
pr: 826
title: "fix: search name highlight for local source"
date: 2026-01-07
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
severity: user-facing
source: backfilled
---

# fix: search name highlight for local source

[#826](https://github.com/macro-inc/macro/pull/826), merged 2026-01-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

search service || local doesn't work if local has a fuzzy match and search response does not, so we prefer the longer term under the basis that it will have a fuzzy match

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
