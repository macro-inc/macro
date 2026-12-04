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
source: enriched
---

# fix(db): renumber crm_contact_emails migrations off a duplicated version

[#10455](https://github.com/macro-inc/macro/pull/10455), merged 2026-11-12.

## Symptom

Fresh SQLx migration runs on main failed on a duplicate key, breaking Cloud Storage CI across PRs.

## Root cause

The CRM contact email pair and the scheduled action parent pair both used versions `20261110150956` and `20261110150957`.

## Fix

The CRM pair is renumbered to `20261110150962` and `20261110150963` with byte-identical SQL. The scheduled action files keep their existing order for dependent migrations.

## How it was found

Fresh database migration reported a duplicate `_sqlx_migrations_pkey` value.

## Prevention

No new regression test added.

## Prior art

- [#10370](https://github.com/macro-inc/macro/pull/10370): Added the CRM migration pair with the duplicate numbers.
- [#10238](https://github.com/macro-inc/macro/pull/10238): Added the scheduled action migration pair with those numbers.
