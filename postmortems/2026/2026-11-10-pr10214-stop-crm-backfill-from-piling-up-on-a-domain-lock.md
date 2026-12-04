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
source: backfilled
---

# fix(crm): stop CRM backfill from piling up on a domain lock

[#10214](https://github.com/macro-inc/macro/pull/10214), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

On 2026-11-10 from 15:55 to 16:08 UTC, a one-member team turned on CRM email consent. That queued a team backfill, which fanned out about 190 CRM contact population jobs at once. Each population transaction took the shared `crm-email:{team}` privacy lock, then the exclusive `(team, domain)` advisory lock, and then ran the mailbox scan (`eligible_interactions`, about 0.35 s) while still holding the domain lock. Most of the contacts were on the same domain, so the jobs ran one at a time: about 190 primary connections each waited about 70 s for the domain lock. Nothing was stuck, and the backlog cleared by itself, but one team's backfill came close to using up the production connection pool.

## Fix

- **Scan before the domain lock.** `populate_contact` and `populate_unfiled_contact` now run the mailbox scan before they take the domain lock. The domain lock is held only for the writes.
  - The shared privacy lock is still held across the scan and the writes. Consent, exclusions and company sync settings change only under the exclusive privacy lock, so they can't change between the scan and the writes.
  - The scan's other inputs are the mailbox's messages. A teardown happens only when a message is deleted, through `depopulate_contact`. Today the domain lock serializes that teardown with the scan. A new `crm-contact:{team}:{link}:{email}` advisory lock now does that job: population holds it from before the scan until commit, and `depopulate_contact` takes it before its domain lock. A stale scan therefore still can't re-create a contact that a teardown just removed. Populations of other addresses on the same domain no longer wait for each other's scans.
  - The team-existence and blocked-domain checks now run before the scan. They are cheap, and the privacy lock and the team `KEY SHARE` keep them valid.
  - The diff of `companies_repo.rs` is large mostly because the two transaction bodies moved, unchanged, into inherent helpers (`populate_company_contact`, `populate_personal_contact`). That lets the trait methods map lock timeouts in one place. `git diff --color-moved` shows the actual changes.
- **Lock timeout.** Population transactions set `SET LOCAL lock_timeout = '5s'`. A wait that times out (`55P03`) comes back as a new `CrmError::Contended`, which HTTP maps to 503. The email-service consumer defers a contended job the same way it defers a busy backfill write (`FailureReason::BackfillWritesBusy`), so the retry doesn't use up one of the queue's deliveries.
- **Per-team cap.** Each `PopulateCrmContact` job now holds one of four per-team Redis slots (`email:backfill:crm_population_slots:{team}`). This reuses the existing backfill write-slot lease, renewal and deferral. A job waits up to 10 s for a slot and is then deferred. Waiting jobs hold no database connection.
- Updated the lock-order notes in the `crm` and `email_service` AGENTS.md files.
- Tests: while one population is paused right after its scan, the domain lock is free, the contact lock is held, and another address on the same domain populates to completion. A separate test shows that a population blocked behind a held domain lock returns `Contended` and writes nothing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
