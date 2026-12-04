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
source: enriched
---

# fix [properties] - internal endpoints

[#65](https://github.com/macro-inc/macro/pull/65), merged 2025-11-11.

## Symptom

_not recorded_

## Root cause

The internal handlers in `delete_entity.rs` and `get_bulk.rs` required a `UserContext` extension. The delete route in `api/internal.rs` also used a different path shape from its OpenAPI declaration.

## Fix

Drop the user extension from both handlers and extract the two delete path parameters as one tuple. Align the router and OpenAPI paths under `/internal/properties/entities` and tag the operations as internal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
