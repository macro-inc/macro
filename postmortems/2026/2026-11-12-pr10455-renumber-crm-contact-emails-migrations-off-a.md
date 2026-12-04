---
pr: 10455
title: "fix(db): renumber crm_contact_emails migrations off a duplicated version"
date: 2026-11-12
area: "db"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20261110150962_crm_contact_emails.sql"
  - "crates/macro_db_client/migrations/20261110150963_crm_contact_emails_backfill.sql"
severity: user-facing
source: backfilled
---

# fix(db): renumber crm_contact_emails migrations off a duplicated version

[#10455](https://github.com/macro-inc/macro/pull/10455), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

#10370 (crm_contact_emails) and #10238 (scheduled_action_parent) both added migrations numbered 20261110150956 and 20261110150957. Every fresh `sqlx migrate run` on main now fails with `duplicate key value violates unique constraint "_sqlx_migrations_pkey"`, so Cloud Storage CI fails for every PR.

Neither pair has been applied anywhere. I checked `_sqlx_migrations` read-only: dev's latest is 20261110150955 and prod's (read replica) is 20261110150952.

## Fix

- Renames the two CRM migrations to 20261110150962 and 20261110150963, after the newest migration on main. The renames are 100% similarity, so the SQL is byte-identical.
- The scheduled_action migrations keep 56–61, because 58–61 depend on 56/57.
- The CRM pair has no dependency on the migrations around it, and the backfill is already `ON CONFLICT DO NOTHING`.
- There are no `.sqlx` query-cache changes, because no query changed. The embedded migrator (macro_db_migrator build.rs) fingerprints the directory and rebuilds.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
