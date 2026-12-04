---
pr: 65
title: "fix [properties] - internal endpoints"
date: 2025-11-11
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/properties_service/src/api/internal.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/delete_entity.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/get_bulk.rs"
severity: user-facing
source: backfilled
---

# fix [properties] - internal endpoints

[#65](https://github.com/macro-inc/macro/pull/65), merged 2025-11-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

fix [propertes] - internal endpoints
- delete entity
- get bulk entity properties

fixes
- remove user context for internal endpoints
- make endpoints links consistent

endpoint was never used before so no impact

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
