---
pr: 10214
title: "fix(crm): stop CRM backfill from piling up on a domain lock"
date: 2026-11-10
area: "crm"
crates:
  - "crm"
  - "email_service"
paths:
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/model.rs"
  - "crates/crm/src/inbound/axum_router.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/population_locks.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/pubsub/backfill/populate_crm_contact.rs"
  - "services/email_service/src/pubsub/backfill/write_slot.rs"
  - "services/email_service/src/util/redis/backfill_write_slots.rs"
severity: user-facing
source: enriched
---

# fix(crm): stop CRM backfill from piling up on a domain lock

[#10214](https://github.com/macro-inc/macro/pull/10214), merged 2026-11-10.

## Symptom

A CRM consent backfill could occupy nearly the entire primary connection pool while jobs waited on one domain.

## Root cause

Population scanned mailbox interactions while holding an exclusive team-domain lock, so same-domain jobs serialized around the scan.

## Fix

`populate_contact` and `populate_unfiled_contact` scan before taking the domain lock. `companies_repo.rs` bounds lock waits and maps contention to `CrmError::Contended`.

## How it was found

A production backfill showed roughly 190 connections queued on the same domain lock.

## Prevention

`companies_repo/test/population_locks.rs` adds coverage for population lock behavior.

## Prior art

None found.
