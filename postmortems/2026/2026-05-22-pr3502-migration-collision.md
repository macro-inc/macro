---
pr: 3502
title: "fix migration collision"
date: 2026-05-22
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20260522131111_team_crm_settings.down.sql"
  - "rust/cloud-storage/macro_db_client/migrations/20260522131111_team_crm_settings.up.sql"
severity: user-facing
source: enriched
---

# fix migration collision

[#3502](https://github.com/macro-inc/macro/pull/3502), merged 2026-05-22.

## Symptom

The CRM settings migration collided with another migration version.

## Root cause

The up and down migration filenames for `team_crm_settings` shared a version already in use.

## Fix

Rename both files in `macro_db_client/migrations/` to use version `20260522131111`. Retain their SQL contents.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
