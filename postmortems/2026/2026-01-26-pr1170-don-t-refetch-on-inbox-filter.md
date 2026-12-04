---
pr: 1170
title: "fix(unified-list): don't refetch on inbox filter"
date: 2026-01-26
area: "unified-list"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
severity: user-facing
source: backfilled
---

# fix(unified-list): don't refetch on inbox filter

[#1170](https://github.com/macro-inc/macro/pull/1170), merged 2026-01-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Defaulting email view correctly makes it such that inbox doesn't trigger a needless soup refetch. Which makes filtering feel much better.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
