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
source: enriched
---

# fix(email): restrict CRM team scope to primary inboxes

[#3994](https://github.com/macro-inc/macro/pull/3994), merged 2026-06-11.

## Symptom

Team-scoped CRM email queries could return data from secondary inboxes attached to a teammate's account.

## Root cause

The team joins in the dynamic email query matched all links owned by a member's account ID, including secondary inboxes.

## Fix

Generate `email_links.is_primary` from the account ID and normalized address. Require it in the team joins for thread candidates, trash labels, and contact resolution in `dynamic/query.rs` and `dynamic/resolve.rs`.

## How it was found

_not recorded_

## Prevention

`email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query.rs` adds `crm_scope_excludes_non_primary_link_threads` with a secondary link in the CRM scope fixture.

## Prior art

- [#3709](https://github.com/macro-inc/macro/pull/3709): It addressed thread selection across team-member inboxes in the same CRM query.
