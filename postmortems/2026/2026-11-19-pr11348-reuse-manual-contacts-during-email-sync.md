---
pr: 11348
title: "fix(crm): reuse manual contacts during email sync"
date: 2026-11-19
area: "crm"
crates:
  - "crm"
  - "web"
paths:
  - ".sqlx/query-4ef3ec90b468075b6b96abf173d27d15665c78ef78e608d5e33d024626a1bec0.json"
  - ".sqlx/query-8451fe9bb3f375aa4b42e85aa161777645fc513d4a16ab4ed56a18643e21ce0a.json"
  - ".sqlx/query-cf6645e0edea4a6a686739e9be38a0a915b2ea4da77b9d31f5ac789cdb466a77.json"
  - "apps/web/tests/email-e2e/full-stack-crm.spec.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/test/contact_emails.rs"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): reuse manual contacts during email sync

[#11348](https://github.com/macro-inc/macro/pull/11348), merged 2026-11-19.

## Symptom

Email sync could create a duplicate contact for a work address already held by a manually created unfiled contact.

## Root cause

`CompaniesRepositoryImpl` located contacts by company and primary address, missing unfiled manual records.

## Fix

`companies_repo.rs` reuses the sole manual unfiled holder of a matching primary address and preserves its company choice. Domain company population remains independent.

## How it was found

Persisted-state browser regressions found duplicate contacts for both provider cases on the baseline.

## Prevention

`crates/crm/src/outbound/companies_repo/test/contact_emails.rs` adds `company_sync_reuses_the_manual_unfiled_contact`. `apps/web/tests/email-e2e/full-stack-crm.spec.ts` checks persisted contacts.

## Prior art

None found.
