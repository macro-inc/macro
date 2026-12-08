---
pr: 3709
title: "fix(email): dedupe team-member thread copies in CRM-scoped queries"
date: 2026-06-02
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/fixtures/email_dynamic_query_crm_dedupe.sql"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query_crm_dedupe_divergent.sql"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query_crm_dedupe_shared.sql"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query.rs"
severity: user-facing
source: enriched
---

# fix(email): dedupe team-member thread copies in CRM-scoped queries

[#3709](https://github.com/macro-inc/macro/pull/3709), merged 2026-06-02.

## Symptom

Team-scoped CRM email results listed a conversation once for each team mailbox that contained it.

## Root cause

In `email/src/outbound/email_pg_repo/dynamic/query.rs`, the team candidate set widened to multiple mailboxes and returned separate thread rows for their copies.

## Fix

Deduplicate team-scoped candidates by the first non-draft message's global ID, using the row ID when no key exists. Prefer the caller's own copy and apply the cursor after choosing a representative so duplicates cannot reappear on later pages.

## How it was found

_not recorded_

## Prevention

Add SQL-shape tests in `email_pg_repo/dynamic/tests.rs` and fixture-backed CRM tests in `email_pg_repo/test/crm_scope_dynamic_query.rs` for representative preference, shared copies, key divergence, and cursor stability.

## Prior art

None found.
