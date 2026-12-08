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
source: enriched
---

# fix [properties-be] - allow view access for publicly shared entities

[#446](https://github.com/macro-inc/macro/pull/446), merged 2025-12-04.

## Symptom

Anonymous callers could not retrieve property values for publicly shared entities.

## Root cause

The `/properties` router in `api/mod.rs` applied JWT decoding to every child route, including entity property reads.

## Fix

The router now initializes user context and attaches a user when available. `api/properties/mod.rs` leaves the entity property GET route available for the public-entity permission check and adds `ensure_user_exists` to the protected routes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
