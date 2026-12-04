---
pr: 9266
title: "fix(properties): keep side panel focus when a first value saves"
date: 2026-11-02
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
severity: user-facing
source: backfilled
---

# fix(properties): keep side panel focus when a first value saves

[#9266](https://github.com/macro-inc/macro/pull/9266), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Picking a first value on an empty side panel property moves its row from a `pending:` placeholder through an optimistic ID to the saved one, and the panel's `For` remounted every row at each step, so keyboard focus fell to the page body. The panel now keys rows by definition ID, as the task title row has since #9195, and `Property.Root` looks for its trigger inside its own element, so a pick in the panel can't land on the title row's copy of the same property. Other lists with the same shape, such as the project overview pills, are left for a follow-up because their rows have real IDs and aren't on this path.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/core/Root.test.tsx`
- `apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.test.tsx`

## Prior art

_not recorded_
