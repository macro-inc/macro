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
source: enriched
---

# fix(db): restore applied migrations to their deployed contents

[#10706](https://github.com/macro-inc/macro/pull/10706), merged 2026-11-13.

## Symptom

Development deployments failed SQLx migration checksum validation.

## Root cause

Two applied migrations changed after deployment, one through an edited comment and the other through an added lock timeout.

## Fix

The patch restores `20261109212700_unify_suggestion_generation.sql` and `20261110011716_delete_suggestions_with_their_kind_rows.sql` to the deployed bytes. It removes the later comment and timeout edits.

## How it was found

SQLx reported checksum failures during deployment.

## Prevention

`.agents/skills/migration-review/SKILL.md` requires byte-for-byte migration immutability and checksum comparison when repairing applied migrations.

## Prior art

None found.
