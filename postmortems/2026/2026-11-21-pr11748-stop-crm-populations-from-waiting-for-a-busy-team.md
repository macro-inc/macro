---
pr: 11748
title: "fix(crm): stop CRM populations from waiting for a busy team's slot"
date: 2026-11-21
area: "crm"
crates:
  - "email"
  - "email_service"
paths:
  - "crates/email/src/domain/backfill_jobs/worker.rs"
  - "crates/email/src/domain/backfill_jobs/worker/crm_contact.rs"
  - "crates/email/src/domain/backfill_jobs/worker/crm_policy.rs"
  - "crates/email/src/domain/backfill_jobs/worker/deferral.rs"
  - "crates/email/src/domain/backfill_jobs/worker/deferral/test.rs"
  - "crates/email/src/domain/backfill_jobs/worker/ports.rs"
  - "crates/email/src/domain/backfill_jobs/worker/test.rs"
  - "crates/email/src/domain/backfill_jobs/worker/test/crm_policy.rs"
  - "crates/email/src/domain/backfill_jobs/worker/write_slot.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/outbound/backfill_jobs/worker/effects.rs"
  - "services/email_service/src/util/redis/backfill_write_slots.rs"
  - "services/email_service/src/util/redis/backfill_write_slots/test.rs"
severity: user-facing
source: backfilled
---

# fix(crm): stop CRM populations from waiting for a busy team's slot

[#11748](https://github.com/macro-inc/macro/pull/11748), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

CRM contact populations and CRM policy history pages run on the shared email backfill queue, and each takes one of four per-team Redis slots. `acquire_crm_population_slot` waited up to 10 s for a slot before deferring. When a team's slots are all taken, every one of that team's populations holds a backfill worker for the full 10 s. A team can be paused by filling its slot set, or be busy with its own populations. A team producing populations at a steady rate can then park most of the fleet's backfill workers in that wait, and other mailboxes' Gmail imports queue behind them. Pausing the team made it worse, because every population then waits the whole 10 s.

## Fix

- `try_acquire_crm_population_slot` (`util/redis/backfill_write_slots.rs`) replaces the waiting acquire. It makes one admission check, with the same span, key, capacity and lease.
- `admit_crm_slot` (`crates/email`, `backfill_jobs/worker/write_slot.rs`) admits populations and history pages. On a refusal it returns `BackfillWritesBusy` carrying `CrmTeamSlotsBusy { retry_after }`, a random 10 to 15 minutes. `deferral::rate_limit` reads that delay the way it reads a Gmail Retry-After, so the operation goes back to the queue through the existing deferral path. The refusal spends no delivery.
- Unchanged:
  - Slots that can't be read still defer with the short backoff (1 s doubling to 60 s).
  - A population that times out on a CRM lock (`CrmError::Contended`) still defers with that short backoff.
  - The fleet-wide backfill write slot still waits up to 10 s.
- Docs: `services/email_service/AGENTS.md`, `docs/CRM_EMAIL_PRIVACY.md`.

Decisions a reviewer may want to question:

- **10 to 15 minutes.** A refused team's slots stay taken for minutes or hours, so retrying in seconds only spends workers. Deferred work is never given up, so a long pause re-delivers its whole backlog once per delay. At 17 new populations a second that is about 100 attempts a second after an hour of pause and about 500 after six hours. Each attempt is a team lookup, one Redis call, an SQS send and delete, and the step's ERROR event. The longer the delay, the less of that churn. 15 minutes is SQS's longest message delay. The jitter spreads a burst refused together. A team that is merely busy waits longer for its later populations, which are not latency-sensitive.
- **The refusal carries its delay**, as `EmailApiError::RateLimited` does, rather than adding a `FailureReason`. That keeps the change to the backfill worker and leaves the shared enum alone.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
