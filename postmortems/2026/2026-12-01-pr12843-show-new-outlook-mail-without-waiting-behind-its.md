---
pr: 12843
title: "fix(email): show new Outlook mail without waiting behind its import"
date: 2026-12-01
area: "email"
crates:
  - "email"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-b4f95cca617753f37ca1c43d29a3ab7c4cb9754707a832bcb81c01a7f4723e15.json"
  - ".sqlx/query-bd38ccfd54efedd8cf46a0058f77c40449914c1709db601609ac6939ebadb99c.json"
  - ".sqlx/query-d2bc6d8c591ca04b3752a82d27c13a05985cb7471e54a1b41f0d5d042fbafec5.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/mailbox_pg/projection.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/projection_order.rs"
  - "crates/macro_db_client/migrations/20261201181913_email_projection_outbox_claim_index.down.sql"
  - "crates/macro_db_client/migrations/20261201181913_email_projection_outbox_claim_index.up.sql"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/outbound/mailbox_projection/test.rs"
severity: user-facing
source: enriched
---

# fix(email): show new Outlook mail without waiting behind its import

[#12843](https://github.com/macro-inc/macro/pull/12843), merged 2026-12-01.

## Symptom

New Outlook messages could take minutes to show in Mail while the mailbox imported history.

## Root cause

Projections were claimed in one FIFO queue, and a failed attachment download left the unprocessed attachments claimed until their leases expired.

## Fix

Claim non-import projections first in `email/src/outbound/mailbox_pg/projection.rs` and align the claim index with that order. Release unprocessed attachment claims in the email worker using the claim identity.

## How it was found

Sampled production traces separated storage completion from projection delay and showed both queue waits and retained attachment claims.

## Prevention

Add projection order cases in `crates/email/src/outbound/mailbox_pg/test/projection_order.rs` and attachment claim cases in `services/email_service/src/outbound/mailbox_projection/test.rs`.

## Prior art

- [#11366](https://github.com/macro-inc/macro/pull/11366): Earlier adjustment for storing new Outlook mail during historical import.
