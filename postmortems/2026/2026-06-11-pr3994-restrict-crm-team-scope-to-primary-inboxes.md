---
pr: 3994
title: "fix(email): restrict CRM team scope to primary inboxes"
date: 2026-06-11
area: "email"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-36f475918166109c36d93d8942503e4016b5fbf0eb92a2f49eb22831a6e13818.json"
  - "rust/cloud-storage/.sqlx/query-c54744aa091017a10ceba8dc5ebc387f9c4e52b7135d491724fad116a773ab56.json"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query_crm_scope.sql"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/resolve.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260611154355_add_email_links_is_primary.sql"
severity: user-facing
source: backfilled
---

# fix(email): restrict CRM team scope to primary inboxes

[#3994](https://github.com/macro-inc/macro/pull/3994), merged 2026-06-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Team-scoped CRM email queries expanded to every email_link owned by a team member, which swept in connected secondary mailboxes (e.g. personal Gmail). Adds a stored generated column `email_links.is_primary` (`macro_id = 'macro|' || lower(email_address)`, recomputed by Postgres so it can never drift) and requires it in all three team_user joins (thread candidates, TRASH labels, contact resolution), so non-primary inboxes can no longer leak threads, contacts, or labels into team scope. The per-user path is unchanged and remains multi-inbox-wide.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
