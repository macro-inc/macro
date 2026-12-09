---
pr: 2180
title: "fix[soup]: allow multiple inbox fiters to be applied"
date: 2026-03-25
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/configs.ts"
severity: user-facing
source: enriched
---

# fix[soup]: allow multiple inbox fiters to be applied

[#2180](https://github.com/macro-inc/macro/pull/2180), merged 2026-03-25.

## Symptom

The Soup inbox could only select one entity-type filter at a time.

## Root cause

`createSoupFilters` set `allowMultiple` to false for the `entity-type` group.

## Fix

`js/app/packages/app/component/next-soup/filters/configs.ts` enables multiple selections
for that group. More than one entity type can remain selected.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
