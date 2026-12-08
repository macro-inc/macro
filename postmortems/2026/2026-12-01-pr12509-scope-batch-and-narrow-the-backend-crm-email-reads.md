---
pr: 12509
title: "fix(crm): scope, batch and narrow the backend CRM email reads"
date: 2026-12-01
area: "crm"
crates:
  - "document_storage_service"
  - "email"
  - "email_e2e"
  - "entity_access"
  - "graphql_email"
  - "graphql_soup_filter_input"
  - "item_filters"
paths:
  - ".sqlx/query-5f5344c42123882cfc95286b3f0574fac843a8f1c3b71a9c5fbb10723cf30f04.json"
  - ".sqlx/query-bd5c8ea47fdb0fc3b671694c4d3938a13df052517c0a5dda630a950a64d58a66.json"
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_crm_hidden_contact_copies.sql"
  - "crates/email/fixtures/email_crm_hidden_contacts.sql"
  - "crates/email/fixtures/email_crm_scope_company.sql"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/hidden_veto.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/hidden_veto/addresses.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/hidden_veto/passes.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query/scope_tree.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_team_read.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_team_read/hidden.rs"
  - "crates/email_e2e/tests/crm.rs"
  - "crates/entity_access/AGENTS.md"
  - "crates/entity_access/src/domain/models.rs"
  - "crates/entity_access/src/domain/ports.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/domain/service/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access/test/batch.rs"
  - "crates/graphql_email/AGENTS.md"
  - "crates/graphql_email/src/loaders.rs"
  - "crates/graphql_email/src/loaders/test.rs"
  - "crates/graphql_email/src/loaders/thread_access.rs"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/graphql_soup_filter_input/src/test.rs"
  - "crates/item_filters/src/ast/email.rs"
  - "crates/item_filters/src/ast/tests.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
  - "services/document_storage_service/src/api/graphql_soup.rs"
severity: user-facing
source: enriched
---

# fix(crm): scope, batch and narrow the backend CRM email reads

[#12509](https://github.com/macro-inc/macro/pull/12509), merged 2026-12-01.

## Symptom

CRM previews could match threads outside the requested scope. Team listings could include threads the reader could not open, and GraphQL pages ran repeated per-thread access checks.

## Root cause

Scope metadata did not always constrain preview SQL, listing eligibility differed from the opening check, and the GraphQL loaders checked permissions separately per row.

## Fix

CRM previews enforce the scope expression on initial and continuation pages. A request-scoped loader batches thread access, and the CRM Team listing applies the corresponding hidden and sync-off filters.

## How it was found

_not recorded_

## Prevention

The CRM scope and hidden-contact SQL tests, `entity_access/src/outbound/pg_access_repo/queries/thread_access/test.rs`, and `graphql_email/src/loaders/test.rs` cover scoped matches, batched access, and hidden records.

## Prior art

- [#12415](https://github.com/macro-inc/macro/pull/12415): Supplies the scoped preview fix incorporated here.
