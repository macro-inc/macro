---
pr: 11592
title: "fix(email): give up Outlook projections that keep failing or crashing"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "macro_db_client"
paths:
  - ".sqlx/query-1490ab77f220df0d206672d750d6b8b527fcde4236bf161a0f7e11232e190af4.json"
  - ".sqlx/query-d2bc6d8c591ca04b3752a82d27c13a05985cb7471e54a1b41f0d5d042fbafec5.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/mailbox/projection/test.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg/projection.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/projection_retries.rs"
  - "crates/macro_db_client/migrations/20261120082138_email_projection_outbox_unfinished_claims.down.sql"
  - "crates/macro_db_client/migrations/20261120082138_email_projection_outbox_unfinished_claims.up.sql"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: enriched
---

# fix(email): give up Outlook projections that keep failing or crashing

[#11592](https://github.com/macro-inc/macro/pull/11592), merged 2026-11-20.

## Symptom

An Outlook projection entry could retry for days or repeatedly restart work that had killed a previous worker.

## Root cause

The projection outbox did not cap counted failures, and an expired lease was reclaimed without counting the prior unfinished attempt.

## Fix

`MailboxProjectionService` uses the shared retry classification to abandon non-recoverable failures after bounded attempts. The Postgres claim path counts unfinished leases and drops entries that reach the stopping threshold.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/mailbox_pg/test/projection_retries.rs` covers retry, abandonment, and unfinished claims.

## Prior art

- [#10107](https://github.com/macro-inc/macro/pull/10107): Bounded equivalent retries for Outlook message reconciliation.
