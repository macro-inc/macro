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
source: backfilled
---

# fix(crm): scan email history before locking the mailbox

[#11481](https://github.com/macro-inc/macro/pull/11481), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Contact population held a shared mailbox row lock across its address-history scan. Overlapping populations made exclusive mailbox writers wait for those scans while occupying pooled connections. In a private PostgreSQL 14 fixture, four concurrent populations made a `FOR UPDATE` writer wait 870 ms; with the scan moved ahead of the lock, it acquired the row in 0.73 ms while all four scans remained active.

## Fix

```
before:  privacy + contact locks → mailbox/member row locks → history scan ───────→ CRM writes → commit
after:   privacy + contact locks → admission (no row lock) → history scan (no row lock)
                                 → mailbox/member row locks → consent recheck → evidence recheck → CRM writes → commit
                                                                                  └ changed: Contended, job deferred, next attempt scans again unlocked
```

The scan returns its result together with the two messages that result comes from. Once the row locks are held, those two messages are read again by primary key. If either no longer says what the scan read, nothing is written and the job is deferred.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
