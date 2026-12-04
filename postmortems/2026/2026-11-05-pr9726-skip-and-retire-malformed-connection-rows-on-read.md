---
pr: 9726
title: "fix(connection-gateway): skip and retire malformed connection rows on read"
date: 2026-11-05
area: "connection-gateway"
crates:
  - "connection_gateway"
paths:
  - "services/connection_gateway/AGENTS.md"
  - "services/connection_gateway/src/service/dynamodb.rs"
  - "services/connection_gateway/src/service/dynamodb/tests.rs"
severity: user-facing
source: backfilled
---

# fix(connection-gateway): skip and retire malformed connection rows on read

[#9726](https://github.com/macro-inc/macro/pull/9726), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

A notification-delete realtime update failed with a 500 from `POST /message/batch_send_unique`: the gateway could not deserialize a stored connection row missing `entity_type`. Lookups deserialized every row of an entity at once, so one bad row failed the whole entity, and `try_join_all` turned that into a 500 for every entity in the batch.

Rows like that come from pings that once updated a row without checking it existed (DynamoDB `UpdateItem` on an absent key creates a `PK`/`SK`/`last_ping`-only row). Both ping writers have been conditional on `attribute_exists(entity_type)` since before the monorepo import, so the remaining rows are legacy ones. Nothing ever cleaned them up, because closing their connection also failed to read them.

MACRO-4307

## Fix

```
query rows ──► read_rows: parse each row on its own
                 ├─ parses                     → returned
                 ├─ missing entry attributes   → conditional delete (attribute_not_exists on each missing one), skipped
                 └─ whole but unreadable       → kept, skipped (e.g. entity type from a newer deploy)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/connection_gateway/src/service/dynamodb/tests.rs`

## Prior art

_not recorded_
