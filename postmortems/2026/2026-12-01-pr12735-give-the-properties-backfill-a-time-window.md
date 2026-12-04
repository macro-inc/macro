---
pr: 12735
title: "fix(search): give the properties backfill a time window"
date: 2026-12-01
area: "search"
crates:
  - "macro_db_client"
  - "properties"
  - "search_processing_service"
  - "system_properties"
paths:
  - ".sqlx/query-4e786b7a2c45d36a2b9e504e75e37f7c69eb25e3e1eb0eab5bad1e325957643b.json"
  - ".sqlx/query-7ea1992a8d6a3e04a6609bae4bd9ff49ca1fa6bdffd50f1708f1017fed04ce8e.json"
  - ".sqlx/query-f0e87140259d264b218ab46e0f15cbcecbb16451f6a891190454e952b923e3ca.json"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261130160254_entity_properties_updated_at_brin.sql"
  - "crates/properties/src/outbound.rs"
  - "crates/properties/src/outbound/entity_ids_with_properties_test.rs"
  - "crates/properties/src/outbound/entity_properties_get_query.rs"
  - "crates/system_properties/src/outbound/pgpool.rs"
  - "crates/system_properties/src/outbound/pgpool/test.rs"
  - "docs/runbooks/search-freshness.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/api/test.rs"
  - "services/search_processing_service/src/domain/models.rs"
  - "services/search_processing_service/src/domain/ports.rs"
  - "services/search_processing_service/src/domain/service.rs"
  - "services/search_processing_service/src/domain/service/test.rs"
  - "services/search_processing_service/src/outbound/source.rs"
severity: user-facing
source: enriched
---

# fix(search): give the properties backfill a time window

[#12735](https://github.com/macro-inc/macro/pull/12735), merged 2026-12-01.

## Symptom

After missed property events, search recovery could not restrict a properties backfill to the outage window.

## Root cause

The properties backfill accepted only entity type, and `entity_properties` lacked a time-window index. Some system property writes also did not refresh `updated_at`.

## Fix

The backfill accepts lower and upper update bounds and scans distinct entity IDs with keyset pagination. The concurrent BRIN index supports the time filter, and system property updates refresh the timestamp.

## How it was found

_not recorded_

## Prevention

`properties/src/outbound/entity_ids_with_properties_test.rs`, `system_properties/src/outbound/pgpool/test.rs`, and the search-processing API and service tests cover the window and update timestamps.

## Prior art

None found.
