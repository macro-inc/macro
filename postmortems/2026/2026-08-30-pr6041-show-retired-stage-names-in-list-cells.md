---
pr: 6041
title: "fix(crm): show retired stage names in list cells"
date: 2026-08-30
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-property/property-helpers.test.ts"
  - "apps/web/src/features/property/utils/formatting.ts"
severity: user-facing
source: enriched
---

# fix(crm): show retired stage names in list cells

[#6041](https://github.com/macro-inc/macro/pull/6041), merged 2026-08-30.

## Symptom

CRM list cells displayed raw IDs for retired Stage values, even though group headers displayed their names.

## Root cause

`formatOptionValueById` searched only the selectable options. Those options excluded the retired stages.

## Fix

`apps/web/src/features/property/utils/formatting.ts` looks up the known option label before falling back to the raw ID. The picker continues to use the current selectable options.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/entity/extractors-property/property-helpers.test.ts` checks that retired Stage IDs format to their labels.

## Prior art

- [#4822](https://github.com/macro-inc/macro/pull/4822): Removed retired stages from the default picker.
