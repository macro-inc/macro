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
source: backfilled
---

# fix(tags): publish an entity event for every item a deleted tag leaves

[#9120](https://github.com/macro-inc/macro/pull/9120), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Deleting a tag or select option strips its id from every entity value in one `UPDATE`, but published only `property_option.deleted`. The search properties indexer and Soup realtime ignore that event because it names no entity, so every item that carried a deleted tag kept the dead id in OpenSearch (and in mounted Soup lists) until someone ran a backfill. Tag merges already avoided this by publishing one `entity_property.updated` per retagged entity.

## Fix

The strip now returns, for each entity it rewrote, the row after the write and the value before it. After commit, the service publishes one `entity_property.updated` per entity, using the helper promote and merge already use:

```
DELETE option ─► lock definition + options
              ─► WITH previous AS (rows holding the ids, ORDER BY id FOR UPDATE)
                 UPDATE ... FROM previous RETURNING new row + previous.values
              ─► DELETE option rows
commit ─► property_option.deleted
       ─► entity_property.updated × N   (search reindex, Soup patch, routines)
```

The `FOR UPDATE` CTE locks the affected rows in a stable order and waits out concurrent value writers, so the reported previous value is the one this statement replaced.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/properties/src/outbound/options_test.rs`

## Prior art

_not recorded_
