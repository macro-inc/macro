---
pr: 13404
title: "fix(crm): keep worked-on people when one correspondent is torn down"
date: 2026-12-03
area: "crm"
crates:
  - "crm"
  - "docs"
  - "email"
  - "email_e2e"
paths:
  - ".sqlx/query-4b49166ae3d18908dd64957f8d07ace670b304532ff91f7592ef5940ba720e40.json"
  - ".sqlx/query-5638f6f5f2dcf46ed80d27b267c0a3bf8b2dcb53c36ddd7e40881826624fe1c3.json"
  - ".sqlx/query-6550d0f315064644597446a8b71d84763ce40e8be6efb7146144dfacc2f81635.json"
  - ".sqlx/query-e7906bd42de06eff9291279715d9f6f1a860c05be610f8b620fe2426d59b2e62.json"
  - ".sqlx/query-eba0daf5b729ebb85e97bb85cf676ea46d76762fc766d2f79043ed4d55dd64f4.json"
  - ".sqlx/query-f02e12acc4eb94e87038663cd9529c7fd39c85c6ae33146e0abd374ea1a4a874.json"
  - ".sqlx/query-f419ff9b35e559aedd0c8623986307a3d445a6a5643262d3efda804e3d04ccc6.json"
  - "apps/docs/product/crm.mdx"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/mailbox_removal.rs"
  - "crates/crm/src/outbound/companies_repo/mailbox_removal/qualify.sql"
  - "crates/crm/src/outbound/companies_repo/test/has_depopulate_target.rs"
  - "crates/crm/src/outbound/companies_repo/test/mailbox_removal.rs"
  - "crates/email/src/domain/backfill_jobs/worker/crm_contact_delete.rs"
  - "crates/email_e2e/tests/crm.rs"
severity: user-facing
source: enriched
---

# fix(crm): keep worked-on people when one correspondent is torn down

[#13404](https://github.com/macro-inc/macro/pull/13404), merged 2026-12-03.

## Symptom

CRM cleanup could delete a person someone had edited, favorited, annotated, or referenced when the last mailbox source disappeared.

## Root cause

Single-contact cleanup used an older deletion predicate. It did not share the retention qualification used for mailbox teardown.

## Fix

Extend `mailbox_removal/qualify.sql` to qualify one contact and use it in `depopulate_contact`. Lock the contact before qualification and remove its source while retaining records protected by the shared criteria.

## How it was found

_not recorded_

## Prevention

Add contact teardown coverage in `companies_repo/test/has_depopulate_target.rs` and `test/mailbox_removal.rs`, and update `email_e2e/tests/crm.rs`.

## Prior art

- [#13309](https://github.com/macro-inc/macro/pull/13309): Established the retention criteria for worked-on records during mailbox teardown.
