---
pr: 582
title: "fix [properties-fe] - hide company entity type from property creation and selection"
date: 2025-12-12
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Properties/hooks/usePropertySelection.ts"
  - "js/app/packages/core/component/Properties/utils/display.ts"
severity: user-facing
source: enriched
---

# fix [properties-fe] - hide company entity type from property creation and selection

[#582](https://github.com/macro-inc/macro/pull/582), merged 2025-12-12.

## Symptom

The property picker offered existing Company entity properties before support for that type was implemented.

## Root cause

The filter in `Properties/hooks/usePropertySelection.ts` checked IDs and existing selections but did not exclude `COMPANY`.

## Fix

The selection filter now excludes properties with `specific_entity_type` set to `COMPANY`. In `Properties/utils/display.ts`, the commented creation option is annotated as unimplemented.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
