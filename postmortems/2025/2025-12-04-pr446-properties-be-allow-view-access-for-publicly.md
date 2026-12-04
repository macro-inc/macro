---
pr: 446
title: "fix [properties-be] - allow view access for publicly shared entities"
date: 2025-12-04
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/properties_service/src/api/mod.rs"
  - "rust/cloud-storage/properties_service/src/api/permissions.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/mod.rs"
severity: user-facing
source: backfilled
---

# fix [properties-be] - allow view access for publicly shared entities

[#446](https://github.com/macro-inc/macro/pull/446), merged 2025-12-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

fix [properties-be] - allow view access for publicly shared entities

- Added fallback permission check in check_entity_view_permission - when get_users_access_level_v2 returns no access, we now check if the entity is publicly shared via SharePermission.isPublic
- Uses existing macro_db_client::share_permission::get::get_*_share_permission functions to determine public visibility

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
