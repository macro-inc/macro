---
pr: 12067
title: "fix(properties): show custom select option names instead of their ids"
date: 2026-11-25
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-property/property-helpers.test.ts"
  - "apps/web/src/features/entity/extractors-property/property-helpers.ts"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/types.ts"
  - "apps/web/src/features/property/utils/select-options.ts"
  - "apps/web/src/lib/queries/properties/entity.test.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
severity: user-facing
source: enriched
---

# fix(properties): show custom select option names instead of their ids

[#12067](https://github.com/macro-inc/macro/pull/12067), merged 2026-11-25.

## Symptom

Custom single- and multi-select fields showed raw option IDs in title pills, side panels, and record details.

## Root cause

The GraphQL property response included IDs without option definitions. `soupPropertyToProperty` supplied options for built-ins but had none for custom selects.

## Fix

Load property definitions for custom selects that need options in `queries/properties/entity.ts`. Merge those options into the properties and let tags keep resolving their names through tag sets.

## How it was found

_not recorded_

## Prevention

`queries/properties/entity.test.tsx` covers waiting for names, skipping unnecessary requests, tags, and failed reads. `property-helpers.test.ts` covers mapping.

## Prior art

None found.
