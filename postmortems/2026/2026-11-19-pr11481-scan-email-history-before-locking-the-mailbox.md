---
pr: 11481
title: "fix(crm): scan email history before locking the mailbox"
date: 2026-11-19
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-58b52224defff0b5cf9aeb8b0c033222f202aa01ba4d4750501b0502a0df89f0.json"
  - ".sqlx/query-7842fe387967ebb56e644d2077937bfdff39a5e341774d3c9abe9a06ab101ddd.json"
  - ".sqlx/query-d2bfc16a9c14a1eabecc25d9116d6495c1dac1aff8a88ce60b49df5d4d720bb5.json"
  - ".sqlx/query-d700a70d48e154237acfae9c6895b738d153eafc3d149f792c486ac3e1469513.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/model.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/email_policy/population.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy/admission.sql"
  - "crates/crm/src/outbound/companies_repo/email_privacy/interactions.sql"
  - "crates/crm/src/outbound/companies_repo/email_privacy/witnesses.sql"
  - "crates/crm/src/outbound/companies_repo/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/population_lifecycle.rs"
  - "crates/crm/src/outbound/companies_repo/test/population_locks.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
severity: user-facing
source: enriched
---

# fix(crm): scan email history before locking the mailbox

[#11481](https://github.com/macro-inc/macro/pull/11481), merged 2026-11-19.

## Symptom

CRM contact population could make exclusive mailbox writers wait while connections remained occupied.

## Root cause

The CRM repository held mailbox and membership row locks while scanning address history.

## Fix

`companies_repo.rs` checks admission and scans history before locking those rows. Once locked, it rechecks consent and the message evidence, and defers the task if that evidence changed.

## How it was found

In a PostgreSQL fixture, four concurrent scans delayed an exclusive writer by 870 ms before the change.

## Prevention

`crates/crm/src/outbound/companies_repo/test/population_lifecycle.rs` and `population_locks.rs` cover evidence and lock behavior.

## Prior art

- [#10214](https://github.com/macro-inc/macro/pull/10214): Addressed CRM backfill contention on domain locks in the same pipeline.
