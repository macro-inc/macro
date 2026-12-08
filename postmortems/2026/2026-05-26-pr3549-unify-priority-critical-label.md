---
pr: 3549
title: "fix(props): unify priority critical label"
date: 2026-05-26
area: "props"
crates: []
paths:
  - "js/app/packages/entity/src/extractors-property/property-helpers.ts"
  - "js/app/packages/entity/src/utils/task-properties.ts"
  - "js/app/packages/property/mocks/mockProperties.ts"
severity: user-facing
source: enriched
---

# fix(props): unify priority critical label

[#3549](https://github.com/macro-inc/macro/pull/3549), merged 2026-05-26.

## Symptom

The frontend used inconsistent labels for the highest task priority.

## Root cause

The frontend lookup and task options used “Urgent” for the priority ID whose display label needed to match “Critical”.

## Fix

Set the label to “Critical” in `property-helpers.ts`, `task-properties.ts`, and `mockProperties.ts`. Keep the same priority option ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
