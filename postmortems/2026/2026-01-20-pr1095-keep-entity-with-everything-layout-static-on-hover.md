---
pr: 1095
title: "fix: keep entity with everything layout static on hover"
date: 2026-01-20
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix: keep entity with everything layout static on hover

[#1095](https://github.com/macro-inc/macro/pull/1095), merged 2026-01-20.

## Symptom

An unchecked entity row shifted when it became highlighted on hover.

## Root cause

In `EntityWithEverything.tsx`, the left-column indicator was removed from the layout when `highlighted` was true.

## Fix

Keep the indicator element mounted for unchecked items and apply `invisible` while highlighted. Its layout space stays reserved.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
