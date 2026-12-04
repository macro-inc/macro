---
pr: 10706
title: "fix(db): restore applied migrations to their deployed contents"
date: 2026-11-13
area: "db"
crates:
  - "macro_db_client"
paths:
  - ".agents/skills/migration-review/SKILL.md"
  - "crates/macro_db_client/migrations/20261109212700_unify_suggestion_generation.sql"
  - "crates/macro_db_client/migrations/20261110011716_delete_suggestions_with_their_kind_rows.sql"
severity: user-facing
source: backfilled
---

# fix(db): restore applied migrations to their deployed contents

[#10706](https://github.com/macro-inc/macro/pull/10706), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two already-applied migrations were edited, causing SQLx checksum validation to fail during dev deploys; restore both files byte for byte to their deployed contents. The later scope comment is left out, and the lock timeout added to the second migration is dropped because an applied migration cannot change. Strengthen the migration-review skill to reject changes to historical comments, whitespace, and timeout settings, and require exact verification of checksum repairs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
