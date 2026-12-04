---
pr: 2997
title: "fix: migration attachment -> entity"
date: 2026-04-30
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20260430120001_chat_attachment_to_entity.down.sql"
  - "rust/cloud-storage/macro_db_client/migrations/20260430120001_chat_attachment_to_entity.up.sql"
severity: user-facing
source: enriched
---

# fix: migration attachment -> entity

[#2997](https://github.com/macro-inc/macro/pull/2997), merged 2026-04-30.

## Symptom

The chat attachment migration could fail on an invalid attachment ID, and rollback could lack legacy fields for rows created after migration.

## Root cause

The up migration cast legacy IDs to UUID without filtering invalid values. The down migration reused old columns that newer rows had never populated.

## Fix

Delete rows whose legacy IDs fail the UUID pattern before the cast in `20260430120001_chat_attachment_to_entity.up.sql`. In the matching down migration, derive missing old attachment types and IDs from the new entity columns before restoring the old schema.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
