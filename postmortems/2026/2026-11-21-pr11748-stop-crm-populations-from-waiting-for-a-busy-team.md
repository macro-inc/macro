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
source: enriched
---

# fix(crm): stop CRM populations from waiting for a busy team's slot

[#11748](https://github.com/macro-inc/macro/pull/11748), merged 2026-11-21.

## Symptom

CRM jobs for a busy team could tie up shared email backfill workers and delay other mail imports.

## Root cause

The Redis team-slot acquisition waited up to ten seconds on each job before deferring it.

## Fix

Attempt admission once in `services/email_service/src/util/redis/backfill_write_slots.rs`. In the worker's `write_slot.rs` and `deferral.rs`, return busy-team work to the queue with a randomized delay.

## How it was found

_not recorded_

## Prevention

Update slot and deferral coverage in `backfill_write_slots/test.rs`, `worker/deferral/test.rs`, and `worker/test/crm_policy.rs`.

## Prior art

- [#8912](https://github.com/macro-inc/macro/pull/8912): Added shared backfill concurrency controls.
