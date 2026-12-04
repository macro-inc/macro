---
pr: 2721
title: "fix(entity_access): channel share"
date: 2026-04-21
area: "entity_access"
crates: []
paths:
  - "rust/cloud-storage/comms_service/src/channel_permissions.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/channel_permission/create.rs"
severity: user-facing
source: enriched
---

# fix(entity_access): channel share

[#2721](https://github.com/macro-inc/macro/pull/2721), merged 2026-04-21.

## Symptom

Channel share permission updates could leave their changes uncommitted or split across different database connections.

## Root cause

`update_channel_share_permission` in `channel_permissions.rs` inserted permissions using the pool and did not explicitly commit the surrounding transaction.

## Fix

`channel_permissions.rs` passes the transaction connection to `insert_channel_share_permission` and commits it before continuing. `create.rs` accepts a generic PostgreSQL executor so the insert can run on that connection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
