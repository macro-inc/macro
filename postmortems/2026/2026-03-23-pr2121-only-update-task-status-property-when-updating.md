---
pr: 2121
title: "fix(properties): only update task status property when updating task status"
date: 2026-03-23
area: "properties"
crates: []
paths:
  - "rust/cloud-storage/system_properties/.sqlx/query-8d21bf0aa4c20589a55cf5777aa9c658fdacea4d0d0c7070aded12cccd373911.json"
  - "rust/cloud-storage/system_properties/src/outbound/pgpool/mod.rs"
severity: user-facing
source: enriched
---

# fix(properties): only update task status property when updating task status

[#2121](https://github.com/macro-inc/macro/pull/2121), merged 2026-03-23.

## Symptom

Changing a task's status could also overwrite its other property values.

## Root cause

The update in `system_properties/src/outbound/pgpool/mod.rs` restricted rows by entity ID alone.

## Fix

Add a `property_definition_id` predicate and bind `SystemPropertyKey::Status.uuid()`. The statement now updates the task's status property row only.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
