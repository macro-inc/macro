---
pr: 1170
title: "fix(unified-list): don't refetch on inbox filter"
date: 2026-01-26
area: "unified-list"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
severity: user-facing
source: enriched
---

# fix(unified-list): don't refetch on inbox filter

[#1170](https://github.com/macro-inc/macro/pull/1170), merged 2026-01-26.

## Symptom

Changing inbox filters could trigger an unnecessary Soup fetch.

## Root cause

The email view option in `UnifiedListView.tsx` depended on the current signal and entity-type filters, which could override the inbox's selected email view.

## Fix

`UnifiedListView.tsx` uses the selected `emailView()` for the email view and defaults other views to `all`. This keeps changes to the inbox filters from switching that query option.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
