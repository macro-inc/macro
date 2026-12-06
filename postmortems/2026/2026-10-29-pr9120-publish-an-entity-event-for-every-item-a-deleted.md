---
pr: 9120
title: "fix(tags): publish an entity event for every item a deleted tag leaves"
date: 2026-10-29
area: "tags"
crates:
  - "properties"
paths:
  - ".sqlx/query-657e0c6418ff6bc4ada878194f855cd596d4b9a03aa07e03d924f815ad5ae95f.json"
  - ".sqlx/query-7538979c27bfef441637be91ea6e375d3d9ca18d25fae8717924adf6ccb52416.json"
  - "crates/properties/README.md"
  - "crates/properties/src/domain/model.rs"
  - "crates/properties/src/domain/ports.rs"
  - "crates/properties/src/domain/service_impl.rs"
  - "crates/properties/src/domain/test.rs"
  - "crates/properties/src/outbound/database_option_writer.rs"
  - "crates/properties/src/outbound/options_test.rs"
  - "crates/properties/src/outbound/properties_pg_repo.rs"
  - "crates/properties/src/outbound/property_option_queries.rs"
severity: user-facing
source: enriched
---

# fix(tags): publish an entity event for every item a deleted tag leaves

[#9120](https://github.com/macro-inc/macro/pull/9120), merged 2026-10-29.

## Symptom

Deleting a tag or select option left its old value in OpenSearch and mounted Soup lists.

## Root cause

Option deletion rewrote every affected value but published only `property_option.deleted`, an event without an entity ID that the downstream indexer and list ignored.

## Fix

`delete_options_in_tx` returns the prior and new property values for each affected row. The service publishes an `entity_property.updated` event per mutation after commit, using the helper shared with option merge and promote.

## How it was found

_not recorded_

## Prevention

`crates/properties/src/domain/test.rs` and `outbound/options_test.rs` cover entity events and mutation snapshots from option deletion.

## Prior art

None found.
